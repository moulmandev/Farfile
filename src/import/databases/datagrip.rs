//! DataGrip, and the database tool of the other JetBrains IDEs: the data
//! sources of `dataSources.xml` (the user name in `dataSources.local.xml`
//! beside), global ones in the IDE's `options` folder and those of the
//! projects it opened lately, and the SSH configurations they go through
//! (`sshConfigs.xml`). Passwords stay in the system's keyring.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use farfile_core::db::Tls;

use super::{Found, Tunnel, Url, libpq_tls};
use crate::profiles::Protocol;

/// `roots` hold one folder per IDE and version (`DataGrip2026.3`…);
/// `projects` is DataGrip's folder of projects.
pub fn read(roots: &[PathBuf], projects: Option<&Path>, home: Option<&Path>) -> Vec<Found> {
    let mut versions: Vec<PathBuf> = roots
        .iter()
        .filter_map(|root| std::fs::read_dir(root).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.join("options").is_dir())
        .collect();
    // The newest version first: it wins over the copies of the older ones.
    versions.sort_by(|a, b| b.file_name().cmp(&a.file_name()));

    let mut ssh = HashMap::new();
    let mut folders: Vec<PathBuf> = Vec::new();
    for version in &versions {
        let options = version.join("options");
        ssh_configs(&options.join("sshConfigs.xml"), home, None, &mut ssh);
        folders.push(options.clone());
        for project in recent_projects(&options.join("recentProjects.xml"), home) {
            folders.push(project.join(".idea"));
        }
    }
    if let Some(projects) = projects
        && let Ok(entries) = std::fs::read_dir(projects)
    {
        folders.extend(entries.flatten().map(|entry| entry.path().join(".idea")));
    }

    let mut seen_folders = HashSet::new();
    let mut seen_sources = HashSet::new();
    let mut found = Vec::new();
    for folder in folders {
        if !seen_folders.insert(folder.clone()) {
            continue;
        }
        let Some(shared) = super::read_text(&folder.join("dataSources.xml")) else {
            continue;
        };
        let project = (folder.file_name().is_some_and(|name| name == ".idea")).then(|| folder.parent()).flatten();
        let mut ssh = ssh.clone();
        if project.is_some() {
            ssh_configs(&folder.join("sshConfigs.xml"), home, project, &mut ssh);
        }
        let local = super::read_text(&folder.join("dataSources.local.xml")).unwrap_or_default();
        for source in sources(&shared, &local, &ssh, home, project) {
            if seen_sources.insert(source.0) {
                found.push(source.1);
            }
        }
    }
    found
}

/// `$USER_HOME$` and `$PROJECT_DIR$` in a path.
fn expand(path: &str, home: Option<&Path>, project: Option<&Path>) -> String {
    let mut path = path.trim().to_owned();
    if let Some(home) = home {
        path = path.replace("$USER_HOME$", &home.display().to_string());
    }
    if let Some(project) = project {
        let project = project.display().to_string();
        path = path.replace("$PROJECT_DIR$", &project).replace("$ProjectFileDir$", &project);
    }
    path
}

fn document(text: &str) -> Option<roxmltree::Document<'_>> {
    roxmltree::Document::parse(text).ok()
}

/// The projects listed in `recentProjects.xml` that exist.
fn recent_projects(path: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let Some(text) = super::read_text(path) else {
        return Vec::new();
    };
    let Some(document) = document(&text) else {
        return Vec::new();
    };
    document
        .descendants()
        .filter_map(|node| match node.tag_name().name() {
            "entry" => node.attribute("key"),
            "option" if node.attribute("name") == Some("lastOpenedProject") => node.attribute("value"),
            _ => None,
        })
        .map(|key| PathBuf::from(expand(key, home, None)))
        .filter(|project| project.join(".idea").join("dataSources.xml").is_file())
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SshConfig {
    host: String,
    port: u16,
    user: String,
    key_path: String,
}

/// The SSH configurations by id; the first one read wins.
fn ssh_configs(path: &Path, home: Option<&Path>, project: Option<&Path>, configs: &mut HashMap<String, SshConfig>) {
    let Some(text) = super::read_text(path) else {
        return;
    };
    let Some(document) = document(&text) else {
        return;
    };
    for node in document.descendants().filter(|node| node.has_tag_name("sshConfig")) {
        let Some(id) = node.attribute("id") else {
            continue;
        };
        let attribute = |name: &str| node.attribute(name).unwrap_or("").trim().to_owned();
        // The default (a key) is left out of the file; a password or the
        // agent are written.
        let by_key = !matches!(node.attribute("authType"), Some("PASSWORD" | "OPEN_SSH"));
        configs.entry(id.to_owned()).or_insert_with(|| SshConfig {
            host: attribute("host"),
            port: super::port(&attribute("port")),
            user: attribute("username"),
            key_path: if by_key { expand(&attribute("keyPath"), home, project) } else { String::new() },
        });
    }
}

/// The data sources of a pair of files, each with its id.
fn sources(
    shared: &str,
    local: &str,
    ssh: &HashMap<String, SshConfig>,
    home: Option<&Path>,
    project: Option<&Path>,
) -> Vec<(String, Found)> {
    let Some(shared) = document(shared) else {
        return Vec::new();
    };
    let local = document(local);
    let local_of = |uuid: &str| {
        local.as_ref().and_then(|local| {
            local
                .descendants()
                .find(|node| node.has_tag_name("data-source") && node.attribute("uuid") == Some(uuid))
        })
    };
    let child_text = |node: roxmltree::Node<'_, '_>, name: &str| {
        node.children()
            .find(|child| child.has_tag_name(name))
            .and_then(|child| child.text())
            .unwrap_or("")
            .trim()
            .to_owned()
    };

    let mut found = Vec::new();
    for node in shared.descendants().filter(|node| node.has_tag_name("data-source")) {
        let uuid = node.attribute("uuid").unwrap_or("").to_owned();
        let url_text = child_text(node, "jdbc-url");
        let url = Url::parse(&url_text);
        let scheme = url.as_ref().map_or("", |url| url.scheme.as_str());
        let driver = child_text(node, "driver-ref");
        let protocol = match (driver.split('.').next().unwrap_or(""), scheme) {
            ("mysql" | "mariadb", _) | (_, "mysql" | "mariadb") => Protocol::MySql,
            ("postgresql" | "redshift" | "cockroach" | "greenplum", _) | (_, "postgresql") => Protocol::Postgres,
            ("mongo", _) | (_, "mongodb" | "mongodb+srv") => Protocol::Mongo,
            _ => continue,
        };
        let local = local_of(&uuid);
        let mut user = local.map(|local| child_text(local, "user-name")).unwrap_or_default();
        if user.is_empty() {
            user = child_text(node, "user-name");
        }

        let mut source = Found {
            name: node.attribute("name").unwrap_or("").trim().to_owned(),
            // Some files start it with a zero-width space.
            group: node.attribute("group").unwrap_or("").trim_matches(|c: char| c.is_whitespace() || c == '\u{200b}').to_owned(),
            protocol,
            ..Found::default()
        };
        match &url {
            Some(_) if protocol == Protocol::Mongo => source.uri = url_text.trim_start_matches("jdbc:").to_owned(),
            Some(url) => {
                (source.host, source.port) = url.host_port();
                source.database = url.path.clone();
                if user.is_empty() {
                    user = url.option("user").map(str::to_owned).unwrap_or_else(|| url.user.clone());
                }
                source.password = url.option("password").map(str::to_owned).or_else(|| url.password.clone());
                if let Some(mode) = url.option("sslmode") {
                    source.tls = libpq_tls(mode);
                }
            }
            None => continue,
        }
        source.user = user;

        if let Some(local) = local {
            let ssl = local.children().find(|child| child.has_tag_name("ssl-config"));
            if let Some(ssl) = ssl.filter(|ssl| child_text(*ssl, "enabled") == "true") {
                source.tls = match child_text(ssl, "mode").to_ascii_uppercase().as_str() {
                    "VERIFY_CA" | "VERIFY_FULL" => Tls::Verify,
                    _ => Tls::Require,
                };
            }
            let properties = local.children().find(|child| child.has_tag_name("ssh-properties"));
            if let Some(properties) = properties.filter(|node| child_text(*node, "enabled") == "true") {
                let id = child_text(properties, "ssh-config-id");
                source.tunnel = if id.is_empty() {
                    // Before 2021: the server written in the data source.
                    Some(Tunnel {
                        host: child_text(properties, "proxy-host"),
                        port: super::port(&child_text(properties, "proxy-port")),
                        user: child_text(properties, "user"),
                        password: None,
                        key_path: if child_text(properties, "use-password") == "true" {
                            String::new()
                        } else {
                            expand(&child_text(properties, "private-key-path"), home, project)
                        },
                    })
                } else {
                    ssh.get(&id).map(|config| Tunnel {
                        host: config.host.clone(),
                        port: config.port,
                        user: config.user.clone(),
                        password: None,
                        key_path: config.key_path.clone(),
                    })
                };
            }
        }
        let id = if uuid.is_empty() { format!("{}@{}", source.name, source.host) } else { uuid };
        found.push((id, source));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHARED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<project version="4">
  <component name="DataSourceManagerImpl" format="xml" multifile-model="true">
    <data-source source="LOCAL" name="shop@localhost" group="&#8203;Clients/Acme" uuid="u1">
      <driver-ref>postgresql</driver-ref>
      <jdbc-url>jdbc:postgresql://127.0.0.1:5433/shop?sslmode=require</jdbc-url>
    </data-source>
    <data-source source="LOCAL" name="blog" uuid="u2">
      <driver-ref>mysql.8</driver-ref>
      <jdbc-url>jdbc:mysql://blog.example:3306?user=wp&amp;password=clear</jdbc-url>
    </data-source>
    <data-source source="LOCAL" name="docs" uuid="u3">
      <driver-ref>mongo</driver-ref>
      <jdbc-url>mongodb://mongo.example:27017</jdbc-url>
    </data-source>
    <data-source source="LOCAL" name="cache" uuid="u4">
      <driver-ref>redis</driver-ref>
      <jdbc-url>jdbc:redis://localhost:6379</jdbc-url>
    </data-source>
  </component>
</project>"#;

    const LOCAL: &str = r#"<project version="4">
  <component name="dataSourceStorageLocal">
    <data-source name="shop@localhost" uuid="u1">
      <secret-storage>master_key</secret-storage>
      <user-name>app</user-name>
      <ssh-properties><enabled>true</enabled><ssh-config-id>s1</ssh-config-id></ssh-properties>
    </data-source>
    <data-source name="docs" uuid="u3">
      <user-name>me</user-name>
      <ssh-properties><enabled>true</enabled><proxy-host>old.example</proxy-host><proxy-port>2200</proxy-port>
        <user>vagrant</user><use-password>false</use-password><private-key-path>$PROJECT_DIR$/.idea/key</private-key-path></ssh-properties>
    </data-source>
  </component>
</project>"#;

    const SSH: &str = r#"<application><component name="SshConfigs"><configs>
  <sshConfig host="bastion.example" id="s1" keyPath="$USER_HOME$/.ssh/id_ed25519" port="22" username="ops" nameFormat="DESCRIPTIVE"/>
  <sshConfig authType="PASSWORD" host="pw.example" id="s2" port="22" username="u"/>
</configs></component></application>"#;

    #[test]
    fn data_sources_are_read_with_their_tunnels() {
        let root = std::env::temp_dir().join(format!("farfile-datagrip-{}", std::process::id()));
        let options = root.join("JetBrains/DataGrip2026.3/options");
        let project = root.join("projects/shop");
        std::fs::create_dir_all(&options).unwrap();
        std::fs::create_dir_all(project.join(".idea")).unwrap();
        std::fs::write(options.join("sshConfigs.xml"), SSH).unwrap();
        std::fs::write(
            options.join("recentProjects.xml"),
            r#"<application><component name="RecentProjectsManager"><option name="additionalInfo"><map>
                 <entry key="$USER_HOME$/projects/shop"><value/></entry>
                 <entry key="$USER_HOME$/projects/gone"><value/></entry>
               </map></option></component></application>"#,
        )
        .unwrap();
        std::fs::write(project.join(".idea/dataSources.xml"), SHARED).unwrap();
        std::fs::write(project.join(".idea/dataSources.local.xml"), LOCAL).unwrap();
        // An older version's copy of the same project: listed once.
        let older = root.join("JetBrains/DataGrip2025.1/options");
        std::fs::create_dir_all(&older).unwrap();
        std::fs::copy(options.join("recentProjects.xml"), older.join("recentProjects.xml")).unwrap();

        let found = read(&[root.join("JetBrains")], None, Some(&root));
        let _ = std::fs::remove_dir_all(&root);

        let names: Vec<&str> = found.iter().map(|found| found.name.as_str()).collect();
        assert_eq!(names, ["shop@localhost", "blog", "docs"], "Redis is left out");
        let shop = &found[0];
        assert_eq!((shop.group.as_str(), shop.host.as_str(), shop.port), ("Clients/Acme", "127.0.0.1", 5433));
        assert_eq!((shop.user.as_str(), shop.database.as_str(), shop.tls), ("app", "shop", Tls::Require));
        let tunnel = shop.tunnel.as_ref().unwrap();
        assert_eq!((tunnel.host.as_str(), tunnel.user.as_str()), ("bastion.example", "ops"));
        assert_eq!(PathBuf::from(&tunnel.key_path), root.join(".ssh/id_ed25519"));

        let blog = &found[1];
        assert_eq!((blog.host.as_str(), blog.user.as_str(), blog.password.as_deref()), ("blog.example", "wp", Some("clear")));
        let docs = &found[2];
        assert_eq!((docs.uri.as_str(), docs.user.as_str()), ("mongodb://mongo.example:27017", "me"));
        assert!(docs.tunnel.is_some(), "the old form, written in the data source");
    }
}
