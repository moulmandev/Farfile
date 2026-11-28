//! A grid as a file: CSV (RFC 4180, a header line, `NULL` as nothing at
//! all, an empty text as `""`) or JSON (an array of objects, values as the
//! text the grid holds, `NULL` as `null`).

use super::Grid;

pub fn csv(grid: &Grid) -> String {
    let mut out = String::new();
    let line = |cells: &mut dyn Iterator<Item = Option<&str>>, out: &mut String| {
        for (index, cell) in cells.enumerate() {
            if index > 0 {
                out.push(',');
            }
            match cell {
                None => {}
                Some(value)
                    if value.is_empty() || value.contains([',', '"', '\n', '\r']) || value.starts_with(' ') || value.ends_with(' ') =>
                {
                    out.push('"');
                    out.push_str(&value.replace('"', "\"\""));
                    out.push('"');
                }
                Some(value) => out.push_str(value),
            }
        }
        out.push_str("\r\n");
    };
    line(&mut grid.columns.iter().map(|column| Some(column.name.as_str())), &mut out);
    for row in &grid.rows {
        line(&mut row.iter().map(|cell| cell.as_deref()), &mut out);
    }
    out
}

pub fn json(grid: &Grid) -> String {
    let rows: Vec<serde_json::Value> = grid
        .rows
        .iter()
        .map(|row| {
            let mut object = serde_json::Map::new();
            for (column, cell) in grid.columns.iter().zip(row) {
                object.insert(
                    column.name.clone(),
                    cell.as_ref().map_or(serde_json::Value::Null, |value| serde_json::Value::String(value.clone())),
                );
            }
            serde_json::Value::Object(object)
        })
        .collect();
    serde_json::to_string_pretty(&rows).unwrap_or_else(|_| "[]".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::GridColumn;

    fn grid() -> Grid {
        Grid {
            columns: ["id", "name", "note"]
                .iter()
                .map(|name| GridColumn {
                    name: (*name).to_owned(),
                    ..GridColumn::default()
                })
                .collect(),
            rows: vec![
                vec![Some("1".to_owned()), Some("a, \"b\"".to_owned()), None],
                vec![Some("2".to_owned()), Some(String::new()), Some("line\nbreak".to_owned())],
            ],
            ..Grid::default()
        }
    }

    #[test]
    fn csv_tells_null_from_empty() {
        assert_eq!(
            csv(&grid()),
            "id,name,note\r\n1,\"a, \"\"b\"\"\",\r\n2,\"\",\"line\nbreak\"\r\n"
        );
    }

    #[test]
    fn json_keeps_the_text_and_null() {
        let value: serde_json::Value = serde_json::from_str(&json(&grid())).unwrap();
        assert_eq!(value[0]["name"], "a, \"b\"");
        assert!(value[0]["note"].is_null());
        assert_eq!(value[1]["name"], "");
    }
}
