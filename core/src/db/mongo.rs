//! MongoDB, through the official driver. Changes are commands
//! (`insert`, `update`, `createIndexes`, `createUser`…): what the user sees
//! before they run is the command itself, in the shell's style
//! ([`super::mongo_json`]), run with `runCommand`.
//!
//! The query editor takes a command document, or what people type in the
//! shell: `db.orders.find({status: 'paid'}).sort({at: -1}).limit(20)`,
//! `db.orders.aggregate([…])`, `insertOne`, `updateMany`,
//! `countDocuments`, `show dbs`, `show collections`…

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use futures_util::TryStreamExt;
use mongodb::bson::{Bson, Document, doc};
use mongodb::options::{ClientOptions, Credential, ServerAddress, TlsOptions};
use mongodb::Client;

use super::mongo_json::{self, render, render_document};
use super::{
    Admin, Browse, ColumnInfo, DatabaseInfo, DbError, DocumentChange, Find, Grid, GridColumn, IndexInfo, Outcome,
    Result, Statement, TableInfo, TableKind, TableRef, Target, Tls, UserInfo, UserRef, elapsed_ms,
};

/// The documents a sample takes to guess a collection's fields.
const SAMPLE: i64 = 100;

pub(crate) struct Engine {
    client: Client,
}

impl Engine {
    pub(crate) async fn connect(target: &Target, endpoint: &(String, u16), tunnel: bool) -> Result<Self> {
        let mut options = if !target.uri.trim().is_empty() && !tunnel {
            let parse = ClientOptions::parse(target.uri.trim());
            // Phones have no /etc/resolv.conf for the SRV records of
            // `mongodb+srv://`: ask a public resolver.
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let parse = parse.resolver_config(mongodb::options::ResolverConfig::cloudflare());
            parse.await.map_err(error)?
        } else {
            let mut options = ClientOptions::default();
            options.hosts = vec![ServerAddress::Tcp {
                host: endpoint.0.clone(),
                port: Some(endpoint.1),
            }];
            if !target.user.trim().is_empty() {
                options.credential = Some(
                    Credential::builder()
                        .username(target.user.trim().to_owned())
                        .password(target.password.clone())
                        .source(if target.database.trim().is_empty() {
                            "admin".to_owned()
                        } else {
                            target.database.trim().to_owned()
                        })
                        .build(),
                );
            }
            // Through a tunnel, the members of a replica set would be named
            // as the server knows them: talk to this one only.
            if tunnel {
                options.direct_connection = Some(true);
            }
            options.tls = match target.tls {
                Tls::Off | Tls::Prefer => None,
                Tls::Require => Some(mongodb::options::Tls::Enabled(
                    TlsOptions::builder().allow_invalid_certificates(true).build(),
                )),
                Tls::Verify => Some(mongodb::options::Tls::Enabled(TlsOptions::default())),
            };
            options
        };
        options.app_name = Some("Farfile".to_owned());
        options.server_selection_timeout = Some(Duration::from_secs(15));
        options.connect_timeout = Some(super::CONNECT_TIMEOUT);
        let client = Client::with_options(options).map_err(error)?;
        let engine = Self { client };
        // Talking to it now tells a wrong password or address at once.
        engine.command("admin", doc! {"ping": 1}).await?;
        Ok(engine)
    }

    async fn command(&self, database: &str, command: Document) -> Result<Document> {
        let database = if database.trim().is_empty() { "admin" } else { database.trim() };
        self.client.database(database).run_command(command).await.map_err(error)
    }

    pub(crate) async fn version(&self) -> String {
        self.command("admin", doc! {"buildInfo": 1})
            .await
            .ok()
            .and_then(|info| info.get_str("version").ok().map(str::to_owned))
            .unwrap_or_default()
    }

    pub(crate) async fn databases(&self) -> Result<Vec<DatabaseInfo>> {
        let databases = self.client.list_databases().await.map_err(error)?;
        Ok(databases
            .into_iter()
            .map(|database| DatabaseInfo {
                name: database.name,
                size: Some(database.size_on_disk),
            })
            .collect())
    }

    pub(crate) async fn tables(&self, database: &str) -> Result<Vec<TableInfo>> {
        let db = self.client.database(database);
        let mut specs: Vec<_> = db
            .list_collections()
            .await
            .map_err(error)?
            .try_collect()
            .await
            .map_err(error)?;
        specs.sort_by(|a, b| a.name.cmp(&b.name));
        let mut tables = Vec::new();
        for spec in specs {
            let view = matches!(spec.collection_type, mongodb::results::CollectionType::View);
            let rows = if view {
                None
            } else {
                db.collection::<Document>(&spec.name)
                    .estimated_document_count()
                    .await
                    .ok()
                    .and_then(|count| i64::try_from(count).ok())
            };
            tables.push(TableInfo {
                kind: if view { TableKind::View } else { TableKind::Collection },
                name: spec.name,
                rows,
                size: None,
                comment: String::new(),
            });
        }
        Ok(tables)
    }

    /// The fields of a sample of the documents, in order of appearance,
    /// with the types seen.
    pub(crate) async fn columns(&self, collection: &TableRef) -> Result<Vec<ColumnInfo>> {
        let documents = self.sample(collection, SAMPLE).await?;
        let mut fields: Vec<(String, Vec<&'static str>, usize)> = Vec::new();
        for document in &documents {
            for (key, value) in document {
                let kind = mongo_json::type_name(value);
                match fields.iter_mut().find(|(name, _, _)| name == key) {
                    Some((_, kinds, seen)) => {
                        *seen += 1;
                        if !kinds.contains(&kind) {
                            kinds.push(kind);
                        }
                    }
                    None => fields.push((key.clone(), vec![kind], 1)),
                }
            }
        }
        if !fields.iter().any(|(name, _, _)| name == "_id") {
            fields.insert(0, ("_id".to_owned(), vec!["objectId"], documents.len()));
        }
        Ok(fields
            .into_iter()
            .map(|(name, kinds, seen)| ColumnInfo {
                primary_key: name == "_id",
                nullable: seen < documents.len() || kinds.contains(&"null"),
                data_type: kinds.join("|"),
                name,
                ..ColumnInfo::default()
            })
            .collect())
    }

    async fn sample(&self, collection: &TableRef, limit: i64) -> Result<Vec<Document>> {
        self.client
            .database(&collection.database)
            .collection::<Document>(&collection.name)
            .find(doc! {})
            .limit(limit)
            .await
            .map_err(error)?
            .try_collect()
            .await
            .map_err(error)
    }

    pub(crate) async fn indexes(&self, collection: &TableRef) -> Result<Vec<IndexInfo>> {
        let models: Vec<_> = self
            .client
            .database(&collection.database)
            .collection::<Document>(&collection.name)
            .list_indexes()
            .await
            .map_err(error)?
            .try_collect()
            .await
            .map_err(error)?;
        Ok(models
            .into_iter()
            .map(|model| {
                let options = model.options.unwrap_or_default();
                let name = options.name.clone().unwrap_or_default();
                IndexInfo {
                    columns: model
                        .keys
                        .iter()
                        .map(|(field, direction)| match direction {
                            Bson::Int32(-1) | Bson::Int64(-1) => format!("-{field}"),
                            Bson::Double(direction) if *direction < 0.0 => format!("-{field}"),
                            Bson::String(kind) => format!("{field} ({kind})"),
                            _ => field.clone(),
                        })
                        .collect(),
                    unique: options.unique.unwrap_or(false) || name == "_id_",
                    primary: name == "_id_",
                    definition: render(&Bson::Document(model.keys.clone()), false),
                    name,
                }
            })
            .collect())
    }

    /// Its options (as `listCollections` gives them) and its indexes.
    pub(crate) async fn definition(&self, collection: &TableRef) -> Result<String> {
        let answer = self
            .command(
                &collection.database,
                doc! {"listCollections": 1, "filter": {"name": &collection.name}},
            )
            .await?;
        let info = answer
            .get_document("cursor")
            .ok()
            .and_then(|cursor| cursor.get_array("firstBatch").ok())
            .and_then(|batch| batch.first())
            .cloned()
            .unwrap_or(Bson::Null);
        let indexes = self
            .command(&collection.database, doc! {"listIndexes": &collection.name})
            .await
            .ok()
            .and_then(|answer| answer.get_document("cursor").ok().cloned())
            .and_then(|cursor| cursor.get_array("firstBatch").ok().cloned())
            .unwrap_or_default();
        Ok(render_document(&doc! {"collection": info, "indexes": indexes}))
    }

    pub(crate) async fn browse(&self, collection: &TableRef, request: &Browse) -> Result<Grid> {
        let filter = parse_or_empty(&request.filter)?;
        let filtered = !filter.is_empty();
        let mut sort = Document::new();
        for order in &request.order {
            sort.insert(order.column.clone(), if order.descending { -1 } else { 1 });
        }
        let limit = if request.limit == 0 { super::DEFAULT_LIMIT as u64 } else { request.limit };
        let coll = self.client.database(&collection.database).collection::<Document>(&collection.name);
        let documents: Vec<Document> = coll
            .find(filter)
            .sort(sort)
            .skip(request.offset)
            .limit(i64::try_from(limit).unwrap_or(i64::MAX))
            .await
            .map_err(error)?
            .try_collect()
            .await
            .map_err(error)?;
        let mut grid = grid_of(&documents, usize::MAX);
        grid.total_estimate = if filtered {
            None
        } else {
            coll.estimated_document_count().await.ok().and_then(|count| i64::try_from(count).ok())
        };
        Ok(grid)
    }

    pub(crate) async fn find(&self, collection: &TableRef, request: &Find) -> Result<Vec<String>> {
        let limit = if request.limit == 0 { super::DEFAULT_LIMIT as u64 } else { request.limit };
        let documents: Vec<Document> = self
            .client
            .database(&collection.database)
            .collection::<Document>(&collection.name)
            .find(parse_or_empty(&request.filter)?)
            .sort(parse_or_empty(&request.sort)?)
            .projection(parse_or_empty(&request.projection)?)
            .skip(request.skip)
            .limit(i64::try_from(limit).unwrap_or(i64::MAX))
            .await
            .map_err(error)?
            .try_collect()
            .await
            .map_err(error)?;
        Ok(documents.iter().map(render_document).collect())
    }

    pub(crate) async fn run_command_text(&self, database: &str, command: &str) -> Result<String> {
        let command = mongo_json::parse(command).map_err(DbError::Refused)?;
        Ok(render_document(&self.command(database, command).await?))
    }

    /// What the user typed: a command document, or the shell's style.
    pub(crate) async fn query(&self, database: &str, text: &str, limit: usize) -> Result<Vec<Outcome>> {
        let start = Instant::now();
        let text = text.trim().trim_end_matches(';').trim();
        let mut outcome = if text.starts_with('{') {
            let command = mongo_json::parse(text).map_err(DbError::Refused)?;
            self.command_outcome(database, command, limit).await?
        } else {
            self.shell(database, &shell::parse(text).map_err(DbError::Refused)?, limit).await?
        };
        outcome.duration_ms = elapsed_ms(start);
        Ok(vec![outcome])
    }

    /// A command's answer, with the documents of its cursor as a grid.
    async fn command_outcome(&self, database: &str, command: Document, limit: usize) -> Result<Outcome> {
        let answer = self.command(database, command).await?;
        let batch: Vec<Document> = answer
            .get_document("cursor")
            .ok()
            .and_then(|cursor| cursor.get_array("firstBatch").ok())
            .map(|batch| batch.iter().filter_map(|item| item.as_document().cloned()).collect())
            .unwrap_or_default();
        let affected = ["nModified", "n"]
            .iter()
            .find_map(|key| answer.get(*key).and_then(Bson::as_i64).or_else(|| answer.get_i32(key).ok().map(i64::from)))
            .and_then(|n| u64::try_from(n).ok());
        if batch.is_empty() {
            return Ok(Outcome {
                documents: vec![render_document(&answer)],
                affected,
                ..Outcome::default()
            });
        }
        Ok(Outcome {
            grid: Some(grid_of(&batch, limit)),
            documents: batch.iter().take(limit).map(render_document).collect(),
            message: format!("{} documents", batch.len().min(limit)),
            ..Outcome::default()
        })
    }

    async fn shell(&self, database: &str, call: &shell::Call, limit: usize) -> Result<Outcome> {
        use shell::Call;
        let db = self.client.database(database);
        let documents_outcome = |documents: Vec<Document>| Outcome {
            grid: Some(grid_of(&documents, limit)),
            message: format!("{} documents", documents.len().min(limit)),
            documents: documents.iter().take(limit).map(render_document).collect(),
            ..Outcome::default()
        };
        Ok(match call {
            Call::ShowDatabases => {
                let documents = self
                    .databases()
                    .await?
                    .into_iter()
                    .map(|info| doc! {"name": info.name, "sizeOnDisk": info.size.map(|size| size as i64)})
                    .collect();
                documents_outcome(documents)
            }
            Call::ShowCollections => {
                let documents = self
                    .tables(database)
                    .await?
                    .into_iter()
                    .map(|info| doc! {"name": info.name, "documents": info.rows})
                    .collect();
                documents_outcome(documents)
            }
            Call::Find {
                collection,
                filter,
                projection,
                sort,
                skip,
                limit: wanted,
                one,
            } => {
                let take = if *one { 1 } else { wanted.map_or(limit, |wanted| (wanted as usize).min(limit)) };
                let mut cursor = db
                    .collection::<Document>(collection)
                    .find(filter.clone())
                    .projection(projection.clone())
                    .sort(sort.clone())
                    .skip(*skip)
                    .limit(i64::try_from(take + 1).unwrap_or(i64::MAX))
                    .await
                    .map_err(error)?;
                let mut documents = Vec::new();
                let mut truncated = false;
                while let Some(document) = cursor.try_next().await.map_err(error)? {
                    if documents.len() < take {
                        documents.push(document);
                    } else {
                        truncated = true;
                        break;
                    }
                }
                let mut outcome = documents_outcome(documents);
                if let Some(grid) = outcome.grid.as_mut() {
                    grid.truncated = truncated && !*one;
                }
                outcome
            }
            Call::Aggregate { collection, pipeline } => {
                let mut cursor = db
                    .collection::<Document>(collection)
                    .aggregate(pipeline.clone())
                    .await
                    .map_err(error)?;
                let mut documents = Vec::new();
                let mut truncated = false;
                while let Some(document) = cursor.try_next().await.map_err(error)? {
                    if documents.len() < limit {
                        documents.push(document);
                    } else {
                        truncated = true;
                        break;
                    }
                }
                let mut outcome = documents_outcome(documents);
                if let Some(grid) = outcome.grid.as_mut() {
                    grid.truncated = truncated;
                }
                outcome
            }
            Call::Count { collection, filter } => {
                let count = db
                    .collection::<Document>(collection)
                    .count_documents(filter.clone())
                    .await
                    .map_err(error)?;
                Outcome {
                    message: format!("{count} documents"),
                    documents: vec![count.to_string()],
                    ..Outcome::default()
                }
            }
            Call::Distinct { collection, field, filter } => {
                let values = db
                    .collection::<Document>(collection)
                    .distinct(field, filter.clone())
                    .await
                    .map_err(error)?;
                Outcome {
                    message: format!("{} values", values.len()),
                    documents: values.iter().map(|value| render(value, false)).collect(),
                    ..Outcome::default()
                }
            }
            Call::Command(command) => self.command_outcome(database, command.clone(), limit).await?,
        })
    }

    /// Runs commands, one after the other; MongoDB has no transaction here.
    pub(crate) async fn execute(&self, statements: &[Statement]) -> Result<Vec<Outcome>> {
        let mut outcomes = Vec::new();
        for statement in statements {
            let start = Instant::now();
            let command = mongo_json::parse(&statement.text).map_err(DbError::Refused)?;
            let mut outcome = self
                .command_outcome(&statement.database, command, super::DEFAULT_LIMIT)
                .await?;
            outcome.statement = statement.text.clone();
            outcome.duration_ms = elapsed_ms(start);
            outcomes.push(outcome);
        }
        Ok(outcomes)
    }

    pub(crate) async fn users(&self) -> Result<Vec<UserInfo>> {
        let answer = self.command("admin", doc! {"usersInfo": {"forAllDBs": true}}).await?;
        let users = answer.get_array("users").cloned().unwrap_or_default();
        Ok(users
            .iter()
            .filter_map(Bson::as_document)
            .map(|user| {
                let roles = roles_of(user);
                UserInfo {
                    user: UserRef {
                        name: user.get_str("user").unwrap_or_default().to_owned(),
                        host: String::new(),
                        database: user.get_str("db").unwrap_or_default().to_owned(),
                    },
                    superuser: roles.iter().any(|role| role.starts_with("root@")),
                    roles,
                    can_login: true,
                }
            })
            .collect())
    }

    /// Its roles, then what they let it do.
    pub(crate) async fn privileges(&self, user: &UserRef) -> Result<Vec<String>> {
        let database = if user.database.is_empty() { "admin" } else { &user.database };
        let answer = self
            .command(
                database,
                doc! {"usersInfo": {"user": &user.name, "db": database}, "showPrivileges": true},
            )
            .await?;
        let Some(info) = answer
            .get_array("users")
            .ok()
            .and_then(|users| users.first())
            .and_then(Bson::as_document)
        else {
            return Ok(Vec::new());
        };
        let mut lines: Vec<String> = roles_of(info).into_iter().map(|role| format!("role {role}")).collect();
        let privileges = info.get_array("inheritedPrivileges").cloned().unwrap_or_default();
        for privilege in privileges.iter().filter_map(Bson::as_document) {
            let resource = privilege.get_document("resource").ok();
            let on = match resource {
                Some(resource) if resource.get_bool("cluster").unwrap_or(false) => "cluster".to_owned(),
                Some(resource) => {
                    let db = resource.get_str("db").unwrap_or_default();
                    let collection = resource.get_str("collection").unwrap_or_default();
                    match (db.is_empty(), collection.is_empty()) {
                        (true, true) => "every database".to_owned(),
                        (false, true) => db.to_owned(),
                        (true, false) => format!("*.{collection}"),
                        (false, false) => format!("{db}.{collection}"),
                    }
                }
                None => String::new(),
            };
            let actions: Vec<&str> = privilege
                .get_array("actions")
                .map(|actions| actions.iter().filter_map(Bson::as_str).collect())
                .unwrap_or_default();
            lines.push(format!("{} on {on}", actions.join(", ")));
        }
        Ok(lines)
    }
}

/// `readWrite@shop` for each role.
fn roles_of(user: &Document) -> Vec<String> {
    user.get_array("roles")
        .map(|roles| {
            roles
                .iter()
                .filter_map(Bson::as_document)
                .map(|role| format!("{}@{}", role.get_str("role").unwrap_or_default(), role.get_str("db").unwrap_or_default()))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_or_empty(text: &str) -> Result<Document> {
    if text.trim().is_empty() {
        return Ok(Document::new());
    }
    mongo_json::parse(text).map_err(DbError::Refused)
}

/// Documents as a grid: a column per top-level field, `_id` first, in order
/// of appearance; the types seen as the column's type.
fn grid_of(documents: &[Document], limit: usize) -> Grid {
    let mut names: Vec<String> = vec!["_id".to_owned()];
    let mut kinds: BTreeMap<String, Vec<&'static str>> = BTreeMap::new();
    for document in documents.iter().take(limit) {
        for (key, value) in document {
            if !names.contains(key) {
                names.push(key.clone());
            }
            let kind = mongo_json::type_name(value);
            let seen = kinds.entry(key.clone()).or_default();
            if !seen.contains(&kind) {
                seen.push(kind);
            }
        }
    }
    if !documents.iter().any(|document| document.contains_key("_id")) {
        names.remove(0);
    }
    Grid {
        columns: names
            .iter()
            .map(|name| GridColumn {
                primary_key: name == "_id",
                data_type: kinds.get(name).map(|kinds| kinds.join("|")).unwrap_or_default(),
                name: name.clone(),
            })
            .collect(),
        rows: documents
            .iter()
            .take(limit)
            .map(|document| names.iter().map(|name| document.get(name).map(mongo_json::cell)).collect())
            .collect(),
        total_estimate: None,
        truncated: documents.len() > limit,
    }
}

fn statement(command: Document, database: &str) -> Statement {
    Statement {
        text: render_document(&command),
        database: database.to_owned(),
        transactional: false,
    }
}

/// The commands that change documents, found by their `_id`.
pub(crate) fn plan_documents(collection: &TableRef, changes: &[DocumentChange]) -> Result<Vec<Statement>> {
    let name = &collection.name;
    let id = |text: &str| -> Result<Bson> { mongo_json::parse_value(text).map_err(DbError::Refused) };
    let document = |text: &str| -> Result<Document> { mongo_json::parse(text).map_err(DbError::Refused) };
    changes
        .iter()
        .map(|change| {
            let command = match change {
                DocumentChange::Insert { document: text } => doc! {"insert": name, "documents": [document(text)?]},
                DocumentChange::Replace { id: key, document: text } => {
                    let key = id(key)?;
                    let replacement = document(text)?;
                    if replacement.keys().any(|field| field.starts_with('$')) {
                        return Err(DbError::Refused(
                            "a replacement is a whole document: no $set or other operator".to_owned(),
                        ));
                    }
                    if replacement.get("_id").is_some_and(|new| *new != key) {
                        return Err(DbError::Refused("a document's _id cannot change".to_owned()));
                    }
                    doc! {"update": name, "updates": [{"q": {"_id": key}, "u": replacement}]}
                }
                DocumentChange::Delete { id: key } => {
                    doc! {"delete": name, "deletes": [{"q": {"_id": id(key)?}, "limit": 1}]}
                }
            };
            Ok(statement(command, &collection.database))
        })
        .collect()
}

/// The commands of a change of structure or of users.
pub(crate) fn plan_admin(action: &Admin) -> Result<Vec<Statement>> {
    let refuse = |what: &str| Err(DbError::Refused(format!("MongoDB has no {what}")));
    let name_of = |value: &str, what: &str| -> Result<String> {
        if value.trim().is_empty() {
            Err(DbError::Refused(format!("the {what} has no name")))
        } else {
            Ok(value.trim().to_owned())
        }
    };
    let auth_database = |user: &UserRef| if user.database.is_empty() { "admin".to_owned() } else { user.database.clone() };
    Ok(match action {
        Admin::CreateDatabase { .. } => {
            return Err(DbError::Refused(
                "a MongoDB database comes with its first collection: create a collection in it".to_owned(),
            ));
        }
        Admin::DropDatabase { name } => vec![statement(doc! {"dropDatabase": 1}, &name_of(name, "database")?)],
        Admin::CreateTable { table, .. } => {
            vec![statement(doc! {"create": name_of(&table.name, "collection")?}, &table.database)]
        }
        Admin::DropTable { table } => vec![statement(doc! {"drop": &table.name}, &table.database)],
        Admin::RenameTable { table, to } => vec![statement(
            doc! {
                "renameCollection": format!("{}.{}", table.database, table.name),
                "to": format!("{}.{}", table.database, name_of(to, "collection")?),
            },
            "admin",
        )],
        Admin::TruncateTable { table } => vec![statement(
            doc! {"delete": &table.name, "deletes": [{"q": {}, "limit": 0}]},
            &table.database,
        )],
        Admin::CreateIndex { table, index } => {
            if index.columns.is_empty() {
                return Err(DbError::Refused("an index needs a field".to_owned()));
            }
            let mut keys = Document::new();
            for field in &index.columns {
                match field.strip_prefix('-') {
                    Some(field) => keys.insert(field.to_owned(), -1),
                    None => keys.insert(field.clone(), 1),
                };
            }
            vec![statement(
                doc! {
                    "createIndexes": &table.name,
                    "indexes": [{"key": keys, "name": name_of(&index.name, "index")?, "unique": index.unique}],
                },
                &table.database,
            )]
        }
        Admin::DropIndex { table, name } => vec![statement(
            doc! {"dropIndexes": &table.name, "index": name_of(name, "index")?},
            &table.database,
        )],
        Admin::AlterTable { .. } => return refuse("columns to change: documents have the fields they hold"),
        Admin::AddForeignKey { .. } | Admin::DropForeignKey { .. } => return refuse("foreign keys"),
        Admin::CreateUser { user, password } => vec![statement(
            doc! {"createUser": name_of(&user.name, "user")?, "pwd": password, "roles": []},
            &auth_database(user),
        )],
        Admin::DropUser { user } => vec![statement(doc! {"dropUser": &user.name}, &auth_database(user))],
        Admin::SetPassword { user, password } => vec![statement(
            doc! {"updateUser": &user.name, "pwd": password},
            &auth_database(user),
        )],
        Admin::Grant { user, privileges, on } | Admin::Revoke { user, privileges, on } => {
            let database = match on {
                super::GrantTarget::Global => "admin".to_owned(),
                super::GrantTarget::Database(database) => database.clone(),
                super::GrantTarget::Table(table) => table.database.clone(),
                super::GrantTarget::Schema { database, .. } => database.clone(),
            };
            if privileges.is_empty() {
                return Err(DbError::Refused("no role chosen".to_owned()));
            }
            let mut roles = Vec::new();
            for role in privileges {
                // Built-in roles, or one of the user's own (`role@db`).
                let (role, db) = role.split_once('@').unwrap_or((role.as_str(), database.as_str()));
                if role.trim().is_empty() || role.contains(['$', '{', '"']) {
                    return Err(DbError::Refused(format!("not a role: {role}")));
                }
                roles.push(Bson::Document(doc! {"role": role.trim(), "db": db.trim()}));
            }
            let verb = if matches!(action, Admin::Grant { .. }) { "grantRolesToUser" } else { "revokeRolesFromUser" };
            let mut command = Document::new();
            command.insert(verb, &user.name);
            command.insert("roles", roles);
            vec![statement(command, &auth_database(user))]
        }
    })
}

/// What a failure of the driver means here.
fn error(failure: mongodb::error::Error) -> DbError {
    use mongodb::error::ErrorKind;
    match failure.kind.as_ref() {
        ErrorKind::Authentication { message, .. } => DbError::AuthRefused(message.clone()),
        ErrorKind::Command(command) => DbError::Statement {
            code: if command.code_name.is_empty() {
                command.code.to_string()
            } else {
                command.code_name.clone()
            },
            message: command.message.clone(),
            position: None,
        },
        ErrorKind::ServerSelection { message, .. } => {
            let lower = message.to_lowercase();
            if lower.contains("authentication") || lower.contains("auth") && lower.contains("fail") {
                DbError::AuthRefused(message.clone())
            } else if lower.contains("tls") || lower.contains("certificate") {
                DbError::Tls(message.clone())
            } else {
                DbError::Unreachable(message.clone())
            }
        }
        ErrorKind::Io(io) => DbError::Unreachable(io.to_string()),
        ErrorKind::DnsResolve { message, .. } => DbError::Unreachable(message.clone()),
        ErrorKind::Write(write) => DbError::Statement {
            code: String::new(),
            message: format!("{write:?}"),
            position: None,
        },
        _ => DbError::Other(failure.to_string()),
    }
}

/// The shell's style, as people type it in the query editor.
mod shell {
    use mongodb::bson::{Bson, Document, doc};

    use super::mongo_json;

    #[derive(Debug, PartialEq)]
    pub(super) enum Call {
        ShowDatabases,
        ShowCollections,
        Find {
            collection: String,
            filter: Document,
            projection: Document,
            sort: Document,
            skip: u64,
            limit: Option<u64>,
            one: bool,
        },
        Aggregate {
            collection: String,
            pipeline: Vec<Document>,
        },
        Count {
            collection: String,
            filter: Document,
        },
        Distinct {
            collection: String,
            field: String,
            filter: Document,
        },
        /// Everything else becomes a command.
        Command(Document),
    }

    /// `db.<collection>.<method>(<args>)`, with `.sort()`, `.limit()` and
    /// `.skip()` after a `find`; `db.getCollection('<name>')` too.
    pub(super) fn parse(text: &str) -> Result<Call, String> {
        let text = text.trim();
        match text.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["show", "dbs" | "databases"] => return Ok(Call::ShowDatabases),
            ["show", "collections" | "tables"] => return Ok(Call::ShowCollections),
            _ => {}
        }
        let rest = text
            .strip_prefix("db.")
            .ok_or("type a command document {…}, or db.<collection>.<method>(…)")?;
        let (collection, rest) = if let Some(rest) = rest.strip_prefix("getCollection(") {
            let (name, rest) = call_args(rest)?;
            let name = match mongo_json::parse_value(&name)? {
                Bson::String(name) => name,
                _ => return Err("getCollection takes a name".to_owned()),
            };
            (name, rest.strip_prefix('.').ok_or("a method was expected after the collection")?)
        } else {
            let dot = method_dot(rest).ok_or("db.<collection>.<method>(…) was expected")?;
            (rest[..dot].to_owned(), &rest[dot + 1..])
        };
        let mut calls = Vec::new();
        let mut rest = rest;
        loop {
            let open = rest.find('(').ok_or("`(` was expected after the method")?;
            let method = rest[..open].trim().to_owned();
            let (args, after) = call_args(&rest[open + 1..])?;
            calls.push((method, args));
            rest = after.trim_start();
            match rest.strip_prefix('.') {
                Some(more) => rest = more,
                None if rest.is_empty() => break,
                None => return Err(format!("unexpected text after the call: {rest}")),
            }
        }
        let (method, args) = calls.remove(0);
        let values = arguments(&args)?;
        let document = |index: usize| -> Result<Document, String> {
            match values.get(index) {
                None | Some(Bson::Null) => Ok(Document::new()),
                Some(Bson::Document(document)) => Ok(document.clone()),
                Some(_) => Err(format!("argument {} of {method} is a document {{…}}", index + 1)),
            }
        };
        let documents = |index: usize| -> Result<Vec<Document>, String> {
            match values.get(index) {
                Some(Bson::Array(items)) => items
                    .iter()
                    .map(|item| item.as_document().cloned().ok_or_else(|| "an array of documents".to_owned()))
                    .collect(),
                _ => Err(format!("{method} takes an array of documents [{{…}}, …]")),
            }
        };
        let call = match method.as_str() {
            "find" | "findOne" => {
                let mut sort = Document::new();
                let mut skip = 0;
                let mut limit = None;
                for (chained, args) in calls {
                    let value = arguments(&args)?.into_iter().next().unwrap_or(Bson::Null);
                    match (chained.as_str(), value) {
                        ("sort", Bson::Document(document)) => sort = document,
                        ("limit", value) => limit = number(&value),
                        ("skip", value) => skip = number(&value).unwrap_or(0),
                        ("pretty" | "toArray", _) => {}
                        (other, _) => return Err(format!("{other}() is not supported after find")),
                    }
                }
                Call::Find {
                    collection,
                    filter: document(0)?,
                    projection: document(1)?,
                    sort,
                    skip,
                    limit,
                    one: method == "findOne",
                }
            }
            "aggregate" => Call::Aggregate {
                collection,
                pipeline: documents(0)?,
            },
            "countDocuments" | "count" => Call::Count {
                collection,
                filter: document(0)?,
            },
            "estimatedDocumentCount" => Call::Command(doc! {"count": &collection}),
            "distinct" => Call::Distinct {
                field: match values.first() {
                    Some(Bson::String(field)) => field.clone(),
                    _ => return Err("distinct takes a field name".to_owned()),
                },
                filter: document(1)?,
                collection,
            },
            "insertOne" => Call::Command(doc! {"insert": &collection, "documents": [document(0)?]}),
            "insertMany" => Call::Command(doc! {"insert": &collection, "documents": documents(0)?}),
            "updateOne" | "updateMany" => Call::Command(doc! {
                "update": &collection,
                "updates": [{"q": document(0)?, "u": document(1)?, "multi": method == "updateMany"}],
            }),
            "replaceOne" => Call::Command(doc! {
                "update": &collection,
                "updates": [{"q": document(0)?, "u": document(1)?}],
            }),
            "deleteOne" | "deleteMany" => Call::Command(doc! {
                "delete": &collection,
                "deletes": [{"q": document(0)?, "limit": if method == "deleteOne" { 1 } else { 0 }}],
            }),
            "createIndex" => {
                let options = document(1)?;
                let mut index = doc! {"key": document(0)?};
                for (key, value) in options {
                    index.insert(key, value);
                }
                if !index.contains_key("name") {
                    let name: Vec<String> = document(0)?
                        .iter()
                        .map(|(field, direction)| format!("{field}_{}", mongo_json::render(direction, false)))
                        .collect();
                    index.insert("name", name.join("_"));
                }
                Call::Command(doc! {"createIndexes": &collection, "indexes": [index]})
            }
            "dropIndex" => Call::Command(doc! {"dropIndexes": &collection, "index": values.first().cloned().unwrap_or(Bson::Null)}),
            "getIndexes" => Call::Command(doc! {"listIndexes": &collection}),
            "drop" => Call::Command(doc! {"drop": &collection}),
            "stats" => Call::Command(doc! {"collStats": &collection}),
            other => return Err(format!("{other}() is not supported: run it as a command document {{…}}")),
        };
        Ok(call)
    }

    fn number(value: &Bson) -> Option<u64> {
        match value {
            Bson::Int32(n) => u64::try_from(*n).ok(),
            Bson::Int64(n) => u64::try_from(*n).ok(),
            Bson::Double(n) if *n >= 0.0 => Some(*n as u64),
            _ => None,
        }
    }

    /// The dot between a collection's name and its method: the last one
    /// before the first `(` (names may hold dots: `db.logs.2024.find()`).
    fn method_dot(text: &str) -> Option<usize> {
        let open = text.find('(')?;
        text[..open].rfind('.')
    }

    /// The arguments of a call up to its closing parenthesis, and what
    /// follows it; strings and nesting are respected.
    fn call_args(text: &str) -> Result<(String, &str), String> {
        let mut depth = 0usize;
        let mut quote: Option<char> = None;
        let mut escaped = false;
        for (index, c) in text.char_indices() {
            if let Some(q) = quote {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
                continue;
            }
            match c {
                '"' | '\'' => quote = Some(c),
                '(' | '[' | '{' => depth += 1,
                ')' if depth == 0 => return Ok((text[..index].to_owned(), &text[index + 1..])),
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        Err("`)` is missing".to_owned())
    }

    fn arguments(text: &str) -> Result<Vec<Bson>, String> {
        if text.trim().is_empty() {
            return Ok(Vec::new());
        }
        match mongo_json::parse_value(&format!("[{text}]"))? {
            Bson::Array(values) => Ok(values),
            _ => Ok(Vec::new()),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn shell_calls_read() {
            assert_eq!(parse("show dbs").unwrap(), Call::ShowDatabases);
            match parse("db.orders.find({status: 'paid'}, {_id: 0}).sort({at: -1}).limit(20).skip(5)").unwrap() {
                Call::Find {
                    collection,
                    filter,
                    projection,
                    sort,
                    skip,
                    limit,
                    one,
                } => {
                    assert_eq!(collection, "orders");
                    assert_eq!(filter, doc! {"status": "paid"});
                    assert_eq!(projection, doc! {"_id": 0});
                    assert_eq!(sort, doc! {"at": -1});
                    assert_eq!((skip, limit, one), (5, Some(20), false));
                }
                other => panic!("{other:?}"),
            }
            match parse("db.getCollection('my.logs').aggregate([{$match: {level: 'error'}}, {$limit: 5}])").unwrap() {
                Call::Aggregate { collection, pipeline } => {
                    assert_eq!(collection, "my.logs");
                    assert_eq!(pipeline.len(), 2);
                }
                other => panic!("{other:?}"),
            }
            match parse("db.logs.2024.updateMany({a: 1}, {$set: {b: \"x)y\"}})").unwrap() {
                Call::Command(command) => {
                    assert_eq!(command.keys().next().unwrap(), "update", "the command's name first");
                    assert_eq!(command.get_str("update").unwrap(), "logs.2024");
                }
                other => panic!("{other:?}"),
            }
            assert!(parse("db.orders.find({}").is_err());
            assert!(parse("select * from orders").is_err());
            assert!(parse("db.orders.mapReduce()").is_err());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{GrantTarget, IndexDef};

    #[test]
    fn document_changes_become_commands() {
        let orders = TableRef::new("shop", "orders");
        let plans = plan_documents(
            &orders,
            &[
                DocumentChange::Insert {
                    document: "{item: 'pen', qty: NumberLong(5)}".to_owned(),
                },
                DocumentChange::Replace {
                    id: "ObjectId(\"65a1b2c3d4e5f60718293a4b\")".to_owned(),
                    document: "{_id: ObjectId(\"65a1b2c3d4e5f60718293a4b\"), item: 'ink'}".to_owned(),
                },
                DocumentChange::Delete { id: "42".to_owned() },
            ],
        )
        .unwrap();
        assert!(plans.iter().all(|plan| plan.database == "shop"));
        assert!(plans[0].text.starts_with("{\n  \"insert\": \"orders\""), "{}", plans[0].text);
        assert!(plans[0].text.contains("NumberLong(5)"));
        let update = mongo_json::parse(&plans[1].text).unwrap();
        assert_eq!(update.keys().next().unwrap(), "update");
        let delete = mongo_json::parse(&plans[2].text).unwrap();
        assert_eq!(
            delete.get_array("deletes").unwrap()[0].as_document().unwrap().get_document("q").unwrap(),
            &doc! {"_id": 42}
        );
        let operator = DocumentChange::Replace {
            id: "1".to_owned(),
            document: "{$set: {a: 1}}".to_owned(),
        };
        assert!(plan_documents(&orders, &[operator]).is_err());
        let moved = DocumentChange::Replace {
            id: "1".to_owned(),
            document: "{_id: 2}".to_owned(),
        };
        assert!(plan_documents(&orders, &[moved]).is_err());
    }

    #[test]
    fn admin_becomes_commands() {
        let orders = TableRef::new("shop", "orders");
        let index = plan_admin(&Admin::CreateIndex {
            table: orders.clone(),
            index: IndexDef {
                name: "by_client".to_owned(),
                columns: vec!["client".to_owned(), "-at".to_owned()],
                unique: false,
            },
        })
        .unwrap();
        let command = mongo_json::parse(&index[0].text).unwrap();
        assert_eq!(command.keys().next().unwrap(), "createIndexes");
        let keys = command.get_array("indexes").unwrap()[0].as_document().unwrap().get_document("key").unwrap().clone();
        assert_eq!(keys, doc! {"client": 1, "at": -1});

        let user = UserRef {
            name: "app".to_owned(),
            host: String::new(),
            database: String::new(),
        };
        let grant = plan_admin(&Admin::Grant {
            user: user.clone(),
            privileges: vec!["readWrite".to_owned(), "read@reports".to_owned()],
            on: GrantTarget::Database("shop".to_owned()),
        })
        .unwrap();
        assert_eq!(grant[0].database, "admin");
        let command = mongo_json::parse(&grant[0].text).unwrap();
        assert_eq!(command.keys().next().unwrap(), "grantRolesToUser");
        assert_eq!(
            command.get_array("roles").unwrap(),
            &vec![Bson::Document(doc! {"role": "readWrite", "db": "shop"}), Bson::Document(doc! {"role": "read", "db": "reports"})]
        );
        assert!(plan_admin(&Admin::AlterTable { table: orders, operations: Vec::new() }).is_err());
        assert!(plan_admin(&Admin::CreateDatabase { name: "x".to_owned() }).is_err());
    }

    #[test]
    fn documents_make_a_grid() {
        let documents = vec![doc! {"_id": 1, "name": "a"}, doc! {"name": "b", "_id": 2, "tags": ["x"]}];
        let grid = grid_of(&documents, 10);
        let names: Vec<&str> = grid.columns.iter().map(|column| column.name.as_str()).collect();
        assert_eq!(names, vec!["_id", "name", "tags"]);
        assert!(grid.columns[0].primary_key);
        assert_eq!(grid.rows[0], vec![Some("1".to_owned()), Some("a".to_owned()), None]);
        assert_eq!(grid.rows[1][2].as_deref(), Some("[\"x\"]"));
    }
}
