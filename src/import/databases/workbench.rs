//! MySQL Workbench: `connections.xml` (its own XML format, GRT), and on
//! Windows the passwords of `workbench_user_data.dat`, which Windows
//! protects for the user. Elsewhere they are in the system's keyring.

use std::path::Path;

use farfile_core::db::Tls;

use super::{Found, Tunnel, expand_home, port, split_host_port};
use crate::import::crypto;
use crate::profiles::Protocol;

/// Saved passwords: the service (`Mysql@host:port`, `ssh@host:port`), the
/// account, the password.
type Vault = Vec<(String, String, String)>;

pub fn read(dir: &Path) -> Vec<Found> {
    let Some(xml) = super::read_text(&dir.join("connections.xml")) else {
        return Vec::new();
    };
    let vault = std::fs::read(dir.join("workbench_user_data.dat"))
        .ok()
        .and_then(|blob| crypto::unprotect(&blob))
        .map(|plain| parse_vault(&plain))
        .unwrap_or_default();
    parse(&xml, &vault)
}

/// Lines of `service \x02 account \x03 password`.
fn parse_vault(plain: &[u8]) -> Vault {
    String::from_utf8_lossy(plain)
        .trim_end_matches('\0')
        .split('\n')
        .filter_map(|line| {
            let (key, password) = line.split_once('\x03')?;
            let (service, account) = key.split_once('\x02')?;
            Some((service.to_owned(), account.to_owned(), password.to_owned()))
        })
        .collect()
}

fn lookup(vault: &Vault, service: &str, account: &str) -> Option<String> {
    vault
        .iter()
        .find(|(saved, user, _)| saved == service && user == account)
        .map(|(_, _, password)| password.clone())
        .filter(|password| !password.is_empty())
}

fn parse(xml: &str, vault: &Vault) -> Vec<Found> {
    let Ok(document) = roxmltree::Document::parse(xml) else {
        return Vec::new();
    };
    document
        .descendants()
        .filter(|node| node.has_tag_name("value") && node.attribute("struct-name") == Some("db.mgmt.Connection"))
        .filter_map(|node| connection(node, vault))
        .collect()
}

fn connection(node: roxmltree::Node<'_, '_>, vault: &Vault) -> Option<Found> {
    let member = |key: &str| {
        node.children()
            .find(|child| child.is_element() && child.attribute("key") == Some(key))
    };
    let text = |node: Option<roxmltree::Node<'_, '_>>| node.and_then(|node| node.text()).unwrap_or("").trim().to_owned();
    let driver = text(member("driver"));
    let driver = driver.strip_prefix("com.mysql.rdbms.mysql.driver.")?;
    // Sockets and named pipes are not reached from here.
    if driver == "native_socket" {
        return None;
    }
    let parameters = member("parameterValues");
    let parameter = |key: &str| {
        text(parameters.and_then(|parameters| {
            parameters
                .children()
                .find(|child| child.is_element() && child.attribute("key") == Some(key))
        }))
    };

    // A slash makes a group, one level only.
    let title = text(member("name"));
    let (group, name) = match title.split_once('/') {
        Some((group, name)) => (group.trim().to_owned(), name.trim().to_owned()),
        None => (String::new(), title),
    };
    let host = match parameter("hostName") {
        host if host.is_empty() => "127.0.0.1".to_owned(),
        host => host,
    };
    let user = parameter("userName");
    let service = text(member("hostIdentifier"));
    let password = lookup(vault, &service, &user).or_else(|| Some(parameter("password")).filter(|p| !p.is_empty()));
    let tls = match parameter("useSSL").as_str() {
        "0" => Tls::Off,
        "2" => Tls::Require,
        "3" | "4" => Tls::Verify,
        _ => Tls::Prefer,
    };

    let tunnel = (driver == "native_sshtun").then(|| {
        let (ssh_host, ssh_port) = split_host_port(&parameter("sshHost"));
        let ssh_user = parameter("sshUserName");
        let ssh_service = format!("ssh@{ssh_host}:{}", if ssh_port == 0 { 22 } else { ssh_port });
        Tunnel {
            password: lookup(vault, &ssh_service, &ssh_user)
                .or_else(|| Some(parameter("sshPassword")).filter(|p| !p.is_empty())),
            host: ssh_host,
            port: ssh_port,
            user: ssh_user,
            key_path: expand_home(&parameter("sshKeyFile")),
        }
    });
    Some(Found {
        name,
        group,
        protocol: Protocol::MySql,
        host,
        port: port(&parameter("port")),
        user,
        password,
        database: parameter("schema"),
        tls,
        tunnel,
        ..Found::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONNECTIONS: &str = r#"<?xml version="1.0"?>
<data grt_format="2.0">
  <value _ptr_="0x1" type="list" content-type="object" content-struct-name="db.mgmt.Connection">
    <value type="object" struct-name="db.mgmt.Connection" id="a" struct-checksum="0x96ba47d8">
      <link type="object" struct-name="db.mgmt.Driver" key="driver">com.mysql.rdbms.mysql.driver.native_sshtun</link>
      <value type="string" key="hostIdentifier">Mysql@127.0.0.1:3306@bastion.example.com:2222</value>
      <value _ptr_="0x3" type="dict" key="parameterValues">
        <value type="string" key="hostName">127.0.0.1</value>
        <value type="int" key="port">3306</value>
        <value type="string" key="schema">shop</value>
        <value type="string" key="sshHost">bastion.example.com:2222</value>
        <value type="string" key="sshKeyFile"></value>
        <value type="string" key="sshUserName">deploy</value>
        <value type="int" key="useSSL">1</value>
        <value type="string" key="userName">app</value>
      </value>
      <value type="string" key="name">Production/shop-db</value>
    </value>
    <value type="object" struct-name="db.mgmt.Connection" id="b">
      <value type="string" key="name">Local</value>
      <link type="object" struct-name="db.mgmt.Driver" key="driver">com.mysql.rdbms.mysql.driver.native</link>
      <value type="string" key="hostIdentifier">Mysql@localhost:3307</value>
      <value type="dict" key="parameterValues">
        <value type="string" key="hostName">localhost</value>
        <value type="int" key="port">3307</value>
        <value type="string" key="userName">root</value>
        <value type="int" key="useSSL">0</value>
      </value>
    </value>
    <value type="object" struct-name="db.mgmt.Connection" id="c">
      <link type="object" struct-name="db.mgmt.Driver" key="driver">com.mysql.rdbms.mysql.driver.native_socket</link>
      <value type="string" key="name">Socket</value>
    </value>
  </value>
</data>"#;

    #[test]
    fn connections_and_their_passwords_are_read() {
        let vault = parse_vault(
            b"Mysql@127.0.0.1:3306@bastion.example.com:2222\x02app\x03db pass\nssh@bastion.example.com:2222\x02deploy\x03ssh pass\n\0",
        );
        let found = parse(CONNECTIONS, &vault);
        assert_eq!(found.len(), 2, "the socket is left out");

        let shop = &found[0];
        assert_eq!((shop.group.as_str(), shop.name.as_str()), ("Production", "shop-db"));
        assert_eq!((shop.host.as_str(), shop.port, shop.user.as_str()), ("127.0.0.1", 3306, "app"));
        assert_eq!((shop.database.as_str(), shop.password.as_deref()), ("shop", Some("db pass")));
        assert_eq!(shop.tls, Tls::Prefer);
        let tunnel = shop.tunnel.as_ref().unwrap();
        assert_eq!((tunnel.host.as_str(), tunnel.port, tunnel.user.as_str()), ("bastion.example.com", 2222, "deploy"));
        assert_eq!(tunnel.password.as_deref(), Some("ssh pass"));

        let local = &found[1];
        assert_eq!((local.name.as_str(), local.port, local.tls), ("Local", 3307, Tls::Off));
        assert!(local.password.is_none() && local.tunnel.is_none());
    }
}
