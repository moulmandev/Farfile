//! The forms of the structure and of the users: what the user fills in,
//! checked, then turned into the engine's [`Admin`], which it turns into
//! statements to show before they run.

use farfile_core::db::{Admin, AlterOp, ColumnDef, ForeignKeyDef, GrantTarget, IndexDef, Kind, TableRef, UserRef};

/// A column as typed in a form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColumnDraft {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    /// An SQL expression, as typed; empty for none.
    pub default: String,
    pub auto_increment: bool,
    /// Create table only: part of the primary key.
    pub primary: bool,
    pub comment: String,
}

impl ColumnDraft {
    pub fn new() -> Self {
        Self {
            nullable: true,
            ..Self::default()
        }
    }

    pub fn of(column: &farfile_core::db::ColumnInfo) -> Self {
        Self {
            name: column.name.clone(),
            data_type: column.data_type.clone(),
            nullable: column.nullable,
            default: column.default.clone().unwrap_or_default(),
            auto_increment: column.auto_increment,
            primary: column.primary_key,
            comment: column.comment.clone(),
        }
    }

    fn def(&self) -> Result<ColumnDef, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(tr!("donnez un nom à chaque colonne").to_owned());
        }
        if self.data_type.trim().is_empty() {
            return Err(tr!("donnez un type à la colonne « {name} »", name));
        }
        Ok(ColumnDef {
            name: name.to_owned(),
            data_type: self.data_type.trim().to_owned(),
            nullable: self.nullable,
            default: Some(self.default.trim().to_owned()).filter(|default| !default.is_empty()),
            auto_increment: self.auto_increment,
            comment: Some(self.comment.trim().to_owned()).filter(|comment| !comment.is_empty()),
        })
    }
}

/// Where privileges apply, as a form chooses it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Database,
    /// PostgreSQL: a schema, and every table in it.
    Schema,
    Table,
    Global,
}

/// Where a server grants: PostgreSQL per database, schema or table (it has
/// no server-wide privileges), MySQL per database, table or for the whole
/// server, MongoDB's roles on a database or on all of them.
pub fn scopes(kind: Kind) -> &'static [Scope] {
    match kind {
        Kind::Postgres => &[Scope::Database, Scope::Schema, Scope::Table],
        Kind::MySql => &[Scope::Database, Scope::Table, Scope::Global],
        Kind::Mongo => &[Scope::Database, Scope::Global],
    }
}

/// Whether a privilege means something where the grant goes: PostgreSQL's
/// databases take CONNECT, CREATE and TEMPORARY only, its tables neither
/// of them. The other servers sort it out themselves.
pub fn applies(kind: Kind, scope: Scope, privilege: &str) -> bool {
    if kind != Kind::Postgres {
        return true;
    }
    match scope {
        Scope::Database => matches!(privilege, "ALL PRIVILEGES" | "CONNECT" | "CREATE" | "TEMPORARY"),
        Scope::Schema => !matches!(privilege, "CONNECT" | "TEMPORARY"),
        Scope::Table => !matches!(privilege, "CONNECT" | "CREATE" | "TEMPORARY" | "USAGE"),
        Scope::Global => false,
    }
}

/// A form of the structure or of the users.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Form {
    CreateDatabase {
        name: String,
    },
    /// MongoDB: a collection (no columns).
    CreateTable {
        database: String,
        schema: Option<String>,
        name: String,
        columns: Vec<ColumnDraft>,
    },
    AddColumn {
        table: TableRef,
        column: ColumnDraft,
    },
    ModifyColumn {
        table: TableRef,
        original: String,
        column: ColumnDraft,
    },
    PrimaryKey {
        table: TableRef,
        columns: Vec<(String, bool)>,
    },
    AddIndex {
        table: TableRef,
        name: String,
        /// SQL: ticked columns; MongoDB: the fields typed, `-field` for a
        /// descending one, separated by commas.
        columns: Vec<(String, bool)>,
        fields: String,
        unique: bool,
    },
    AddForeignKey {
        table: TableRef,
        name: String,
        columns: Vec<(String, bool)>,
        /// In the same database (and schema).
        references: String,
        referenced_columns: String,
        on_delete: String,
        on_update: String,
    },
    RenameTable {
        table: TableRef,
        to: String,
    },
    CreateUser {
        name: String,
        /// MySQL: where it may log in from.
        host: String,
        password: String,
        /// MongoDB: its authentication database.
        database: String,
    },
    SetPassword {
        user: UserRef,
        password: String,
    },
    Privileges {
        user: UserRef,
        /// Revoke instead of grant.
        revoke: bool,
        names: Vec<(String, bool)>,
        scope: Scope,
        database: String,
        /// PostgreSQL: the schema, for [`Scope::Schema`] and [`Scope::Table`]
        /// (`public` when empty).
        schema: String,
        /// The table, for [`Scope::Table`].
        table: String,
    },
}

/// The referential actions offered for foreign keys; empty is the server's
/// default.
pub const ACTIONS: [&str; 6] = ["", "CASCADE", "SET NULL", "SET DEFAULT", "RESTRICT", "NO ACTION"];

impl Form {
    /// The form's title.
    pub fn title(&self, kind: Kind) -> String {
        match self {
            Self::CreateDatabase { .. } => tr!("Nouvelle base de données").to_owned(),
            Self::CreateTable { .. } if kind == Kind::Mongo => tr!("Nouvelle collection").to_owned(),
            Self::CreateTable { .. } => tr!("Nouvelle table").to_owned(),
            Self::AddColumn { .. } => tr!("Nouvelle colonne").to_owned(),
            Self::ModifyColumn { original, .. } => tr!("Modifier la colonne « {name} »", name = original),
            Self::PrimaryKey { .. } => tr!("Clé primaire").to_owned(),
            Self::AddIndex { .. } => tr!("Nouvel index").to_owned(),
            Self::AddForeignKey { .. } => tr!("Nouvelle clé étrangère").to_owned(),
            Self::RenameTable { table, .. } => tr!("Renommer « {name} »", name = table.name),
            Self::CreateUser { .. } => tr!("Nouvel utilisateur").to_owned(),
            Self::SetPassword { user, .. } => tr!("Mot de passe de « {name} »", name = user.name),
            Self::Privileges {
                revoke: false, user, ..
            } => tr!("Accorder des droits à « {name} »", name = user.name),
            Self::Privileges { revoke: true, user, .. } => tr!("Retirer des droits à « {name} »", name = user.name),
        }
    }

    /// What the form asks for, checked.
    pub fn admin(&self, kind: Kind) -> Result<Admin, String> {
        let named = |text: &str, what: &str| -> Result<String, String> {
            let text = text.trim();
            if text.is_empty() {
                Err(tr!("indiquez {what}", what))
            } else {
                Ok(text.to_owned())
            }
        };
        let ticked = |columns: &[(String, bool)]| -> Vec<String> {
            columns
                .iter()
                .filter(|(_, on)| *on)
                .map(|(name, _)| name.clone())
                .collect()
        };
        Ok(match self {
            Self::CreateDatabase { name } => Admin::CreateDatabase {
                name: named(name, tr!("un nom"))?,
            },
            Self::CreateTable {
                database,
                schema,
                name,
                columns,
            } => {
                let name = named(name, tr!("un nom"))?;
                let table = TableRef {
                    database: database.clone(),
                    schema: schema.clone(),
                    name,
                };
                if kind == Kind::Mongo {
                    Admin::CreateTable {
                        table,
                        columns: Vec::new(),
                        primary_key: Vec::new(),
                    }
                } else {
                    if columns.is_empty() {
                        return Err(tr!("ajoutez au moins une colonne").to_owned());
                    }
                    let defs = columns.iter().map(ColumnDraft::def).collect::<Result<Vec<_>, _>>()?;
                    let primary_key = columns
                        .iter()
                        .filter(|column| column.primary)
                        .map(|column| column.name.trim().to_owned())
                        .collect();
                    Admin::CreateTable {
                        table,
                        columns: defs,
                        primary_key,
                    }
                }
            }
            Self::AddColumn { table, column } => Admin::AlterTable {
                table: table.clone(),
                operations: vec![AlterOp::AddColumn(column.def()?)],
            },
            Self::ModifyColumn {
                table,
                original,
                column,
            } => {
                let def = column.def()?;
                // A rename alone is clearer as a rename.
                Admin::AlterTable {
                    table: table.clone(),
                    operations: vec![AlterOp::ModifyColumn {
                        name: original.clone(),
                        column: def,
                    }],
                }
            }
            Self::PrimaryKey { table, columns } => {
                let chosen = ticked(columns);
                Admin::AlterTable {
                    table: table.clone(),
                    operations: vec![if chosen.is_empty() {
                        AlterOp::DropPrimaryKey
                    } else {
                        AlterOp::SetPrimaryKey(chosen)
                    }],
                }
            }
            Self::AddIndex {
                table,
                name,
                columns,
                fields,
                unique,
            } => {
                let columns: Vec<String> = if kind == Kind::Mongo {
                    fields
                        .split(',')
                        .map(|field| field.trim().to_owned())
                        .filter(|field| !field.is_empty())
                        .collect()
                } else {
                    ticked(columns)
                };
                if columns.is_empty() {
                    return Err(tr!("choisissez au moins une colonne").to_owned());
                }
                let name = match name.trim() {
                    "" => index_name(kind, &table.name, &columns, *unique),
                    name => name.to_owned(),
                };
                Admin::CreateIndex {
                    table: table.clone(),
                    index: IndexDef {
                        name,
                        columns,
                        unique: *unique,
                    },
                }
            }
            Self::AddForeignKey {
                table,
                name,
                columns,
                references,
                referenced_columns,
                on_delete,
                on_update,
            } => {
                let columns = ticked(columns);
                if columns.is_empty() {
                    return Err(tr!("choisissez au moins une colonne").to_owned());
                }
                let referenced: Vec<String> = referenced_columns
                    .split(',')
                    .map(|name| name.trim().to_owned())
                    .filter(|name| !name.is_empty())
                    .collect();
                if referenced.len() != columns.len() {
                    return Err(tr!("autant de colonnes référencées que de colonnes, dans le même ordre").to_owned());
                }
                let name = match name.trim() {
                    "" => foreign_key_name(&table.name, &columns),
                    name => name.to_owned(),
                };
                Admin::AddForeignKey {
                    table: table.clone(),
                    key: ForeignKeyDef {
                        name,
                        columns,
                        references: TableRef {
                            database: table.database.clone(),
                            schema: table.schema.clone(),
                            name: named(references, tr!("la table référencée"))?,
                        },
                        referenced_columns: referenced,
                        on_delete: on_delete.clone(),
                        on_update: on_update.clone(),
                    },
                }
            }
            Self::RenameTable { table, to } => Admin::RenameTable {
                table: table.clone(),
                to: named(to, tr!("un nom"))?,
            },
            Self::CreateUser {
                name,
                host,
                password,
                database,
            } => {
                if password.is_empty() {
                    return Err(tr!("indiquez un mot de passe").to_owned());
                }
                Admin::CreateUser {
                    user: UserRef {
                        name: named(name, tr!("un nom"))?,
                        host: if kind == Kind::MySql && host.trim().is_empty() {
                            "%".to_owned()
                        } else {
                            host.trim().to_owned()
                        },
                        database: database.trim().to_owned(),
                    },
                    password: password.clone(),
                }
            }
            Self::SetPassword { user, password } => {
                if password.is_empty() {
                    return Err(tr!("indiquez un mot de passe").to_owned());
                }
                Admin::SetPassword {
                    user: user.clone(),
                    password: password.clone(),
                }
            }
            Self::Privileges {
                user,
                revoke,
                names,
                scope,
                database,
                schema,
                table,
            } => {
                // What is ticked and means something there (a tick hidden
                // by another scope stays out).
                let privileges: Vec<String> = names
                    .iter()
                    .filter(|(name, on)| *on && applies(kind, *scope, name))
                    .map(|(name, _)| name.clone())
                    .collect();
                if privileges.is_empty() {
                    return Err(tr!("choisissez au moins un droit").to_owned());
                }
                let schema = match schema.trim() {
                    "" if kind == Kind::Postgres => Some("public".to_owned()),
                    "" => None,
                    schema => Some(schema.to_owned()),
                };
                let on = match scope {
                    Scope::Global => GrantTarget::Global,
                    Scope::Database => GrantTarget::Database(named(database, tr!("une base de données"))?),
                    Scope::Schema => GrantTarget::Schema {
                        database: named(database, tr!("une base de données"))?,
                        schema: schema.unwrap_or_else(|| "public".to_owned()),
                    },
                    Scope::Table => GrantTarget::Table(TableRef {
                        database: named(database, tr!("une base de données"))?,
                        schema,
                        name: named(table, tr!("une table"))?,
                    }),
                };
                if *revoke {
                    Admin::Revoke {
                        user: user.clone(),
                        privileges,
                        on,
                    }
                } else {
                    Admin::Grant {
                        user: user.clone(),
                        privileges,
                        on,
                    }
                }
            }
        })
    }
}

/// The name of an index left unnamed, as the servers name their own:
/// MongoDB `field_1_other_-1`, SQL `table_column_idx` (`_key` when unique).
pub fn index_name(kind: Kind, table: &str, columns: &[String], unique: bool) -> String {
    if kind == Kind::Mongo {
        let keys: Vec<String> = columns
            .iter()
            .map(|field| match field.strip_prefix('-') {
                Some(field) => format!("{field}_-1"),
                None => format!("{field}_1"),
            })
            .collect();
        return keys.join("_");
    }
    shortened(format!(
        "{table}_{}_{}",
        columns.join("_"),
        if unique { "key" } else { "idx" }
    ))
}

/// The name of a foreign key left unnamed: `table_column_fkey`.
pub fn foreign_key_name(table: &str, columns: &[String]) -> String {
    shortened(format!("{table}_{}_fkey", columns.join("_")))
}

/// Within what every server takes as a name (63 bytes for PostgreSQL).
fn shortened(mut name: String) -> String {
    while name.len() > 63 {
        name.pop();
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_and_keys_left_unnamed_get_a_name() {
        let columns = vec!["name".to_owned(), "-age".to_owned()];
        assert_eq!(index_name(Kind::Mongo, "people", &columns, false), "name_1_age_-1");
        let columns = vec!["client".to_owned(), "at".to_owned()];
        assert_eq!(
            index_name(Kind::Postgres, "orders", &columns, true),
            "orders_client_at_key"
        );
        assert_eq!(
            index_name(Kind::MySql, "orders", &columns, false),
            "orders_client_at_idx"
        );
        assert_eq!(foreign_key_name("orders", &["client".to_owned()]), "orders_client_fkey");
        assert_eq!(index_name(Kind::Postgres, &"t".repeat(80), &columns, false).len(), 63);
        let form = Form::AddIndex {
            table: TableRef::new("shop", "orders"),
            name: " ".to_owned(),
            columns: vec![("client".to_owned(), true), ("at".to_owned(), false)],
            fields: String::new(),
            unique: false,
        };
        match form.admin(Kind::MySql).unwrap() {
            Admin::CreateIndex { index, .. } => assert_eq!(index.name, "orders_client_idx"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_table_needs_named_and_typed_columns() {
        let mut form = Form::CreateTable {
            database: "shop".to_owned(),
            schema: None,
            name: " items ".to_owned(),
            columns: vec![ColumnDraft {
                name: "id".to_owned(),
                data_type: "int".to_owned(),
                primary: true,
                auto_increment: true,
                ..ColumnDraft::new()
            }],
        };
        let Admin::CreateTable {
            table,
            columns,
            primary_key,
        } = form.admin(Kind::MySql).unwrap()
        else {
            panic!("a table");
        };
        assert_eq!(
            (table.name.as_str(), columns.len(), primary_key),
            ("items", 1, vec!["id".to_owned()])
        );
        if let Form::CreateTable { columns, .. } = &mut form {
            columns.push(ColumnDraft {
                name: "name".to_owned(),
                ..ColumnDraft::new()
            });
        }
        assert!(form.admin(Kind::MySql).is_err(), "a column without a type");
        // A collection has no columns.
        let collection = Form::CreateTable {
            database: "shop".to_owned(),
            schema: None,
            name: "orders".to_owned(),
            columns: Vec::new(),
        };
        assert!(collection.admin(Kind::Mongo).is_ok());
        assert!(collection.admin(Kind::Postgres).is_err());
    }

    #[test]
    fn grants_say_where_they_apply() {
        let user = UserRef {
            name: "app".to_owned(),
            host: "%".to_owned(),
            database: String::new(),
        };
        let form = Form::Privileges {
            user: user.clone(),
            revoke: false,
            names: vec![("SELECT".to_owned(), true), ("DROP".to_owned(), false)],
            scope: Scope::Table,
            database: "shop".to_owned(),
            schema: String::new(),
            table: "items".to_owned(),
        };
        assert_eq!(
            form.admin(Kind::MySql).unwrap(),
            Admin::Grant {
                user,
                privileges: vec!["SELECT".to_owned()],
                on: GrantTarget::Table(TableRef::new("shop", "items")),
            }
        );
        let none = Form::Privileges {
            user: UserRef::default(),
            revoke: true,
            names: vec![("SELECT".to_owned(), false)],
            scope: Scope::Global,
            database: String::new(),
            schema: String::new(),
            table: String::new(),
        };
        assert!(none.admin(Kind::MySql).is_err());
    }

    #[test]
    fn postgresql_grants_only_what_applies_where_it_goes() {
        let user = UserRef {
            name: "reporting".to_owned(),
            ..UserRef::default()
        };
        let mut form = Form::Privileges {
            user: user.clone(),
            revoke: false,
            names: vec![("SELECT".to_owned(), true), ("CONNECT".to_owned(), true)],
            scope: Scope::Database,
            database: "shop".to_owned(),
            schema: String::new(),
            table: String::new(),
        };
        assert_eq!(
            form.admin(Kind::Postgres).unwrap(),
            Admin::Grant {
                user: user.clone(),
                privileges: vec!["CONNECT".to_owned()],
                on: GrantTarget::Database("shop".to_owned()),
            }
        );
        if let Form::Privileges { scope, .. } = &mut form {
            *scope = Scope::Schema;
        }
        assert_eq!(
            form.admin(Kind::Postgres).unwrap(),
            Admin::Grant {
                user,
                privileges: vec!["SELECT".to_owned()],
                on: GrantTarget::Schema {
                    database: "shop".to_owned(),
                    schema: "public".to_owned(),
                },
            }
        );
        assert!(!scopes(Kind::Postgres).contains(&Scope::Global));
        assert!(applies(Kind::MySql, Scope::Database, "SELECT"));
        assert!(!applies(Kind::Postgres, Scope::Table, "CONNECT"));
    }

    #[test]
    fn a_mysql_user_logs_in_from_anywhere_by_default() {
        let form = Form::CreateUser {
            name: "app".to_owned(),
            host: " ".to_owned(),
            password: "s3cret".to_owned(),
            database: String::new(),
        };
        let Admin::CreateUser { user, .. } = form.admin(Kind::MySql).unwrap() else {
            panic!("a user");
        };
        assert_eq!(user.host, "%");
        let empty = Form::CreateUser {
            name: "app".to_owned(),
            host: String::new(),
            password: String::new(),
            database: String::new(),
        };
        assert!(empty.admin(Kind::Postgres).is_err());
    }

    #[test]
    fn foreign_keys_pair_their_columns() {
        let table = TableRef::new("shop", "orders");
        let mut form = Form::AddForeignKey {
            table: table.clone(),
            name: String::new(),
            columns: vec![("item_id".to_owned(), true)],
            references: "items".to_owned(),
            referenced_columns: "id, other".to_owned(),
            on_delete: "CASCADE".to_owned(),
            on_update: String::new(),
        };
        assert!(form.admin(Kind::MySql).is_err(), "two referenced columns for one");
        if let Form::AddForeignKey { referenced_columns, .. } = &mut form {
            *referenced_columns = "id".to_owned();
        }
        let Admin::AddForeignKey { key, .. } = form.admin(Kind::MySql).unwrap() else {
            panic!("a key");
        };
        assert_eq!(key.references, TableRef::new("shop", "items"));
        assert_eq!(key.on_delete, "CASCADE");
    }
}
