//! Zero-dependency RFC-4180 CSV parser/serializer and typed JSON table projector
//! enabling cross-format claim consistency checks across evidence ledgers.

use crate::json::{json_obj, JsonValue};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvTable {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl CsvTable {
    pub fn parse(input: &str) -> Result<Self, String> {
        let mut records: Vec<Vec<String>> = Vec::new();
        let mut cur_row: Vec<String> = Vec::new();
        let mut cur_field = String::new();
        let mut in_quotes = false;
        let bytes = input.as_bytes();
        let mut i = 0usize;

        while i < bytes.len() {
            let b = bytes[i];
            if in_quotes {
                if b == b'"' {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'"' {
                        cur_field.push('"');
                        i += 2;
                        continue;
                    } else {
                        in_quotes = false;
                    }
                } else {
                    cur_field.push(b as char);
                }
            } else if b == b'"' {
                in_quotes = true;
            } else if b == b',' {
                cur_row.push(std::mem::take(&mut cur_field));
            } else if b == b'\r' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    i += 1;
                }
                cur_row.push(std::mem::take(&mut cur_field));
                if !(cur_row.len() == 1 && cur_row[0].is_empty()) {
                    records.push(std::mem::take(&mut cur_row));
                } else {
                    cur_row.clear();
                }
            } else if b == b'\n' {
                cur_row.push(std::mem::take(&mut cur_field));
                if !(cur_row.len() == 1 && cur_row[0].is_empty()) {
                    records.push(std::mem::take(&mut cur_row));
                } else {
                    cur_row.clear();
                }
            } else {
                cur_field.push(b as char);
            }
            i += 1;
        }
        if in_quotes {
            return Err("unterminated CSV quoted field".to_string());
        }
        if !cur_field.is_empty() || !cur_row.is_empty() {
            cur_row.push(cur_field);
            records.push(cur_row);
        }
        if records.is_empty() {
            return Err("CSV input has no header row".to_string());
        }
        let headers = records.remove(0);
        let col_count = headers.len();
        for (r_idx, r) in records.iter().enumerate() {
            if r.len() != col_count {
                return Err(format!(
                    "CSV row {} has {} columns, header has {}",
                    r_idx + 1,
                    r.len(),
                    col_count
                ));
            }
        }
        Ok(Self {
            headers,
            rows: records,
        })
    }

    pub fn col_index(&self, name: &str) -> Option<usize> {
        self.headers.iter().position(|h| h == name)
    }

    pub fn to_json_array(&self) -> JsonValue {
        let objs = self
            .rows
            .iter()
            .map(|r| {
                let pairs = self
                    .headers
                    .iter()
                    .zip(r.iter())
                    .map(|(h, v)| (h.as_str(), infer_scalar_json(v)))
                    .collect();
                json_obj(pairs)
            })
            .collect();
        JsonValue::Array(objs)
    }

    pub fn to_csv_string(&self) -> String {
        let mut out = String::new();
        write_csv_row(&mut out, &self.headers);
        for r in &self.rows {
            write_csv_row(&mut out, r);
        }
        out
    }
}

fn write_csv_row(out: &mut String, cols: &[String]) {
    for (idx, c) in cols.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        if c.contains(',') || c.contains('"') || c.contains('\n') || c.contains('\r') {
            out.push('"');
            for ch in c.chars() {
                if ch == '"' {
                    out.push('"');
                }
                out.push(ch);
            }
            out.push('"');
        } else {
            out.push_str(c);
        }
    }
    out.push('\n');
}

fn infer_scalar_json(raw: &str) -> JsonValue {
    let trimmed = raw.trim();
    if trimmed == "true" {
        JsonValue::Bool(true)
    } else if trimmed == "false" {
        JsonValue::Bool(false)
    } else if let Ok(num) = trimmed.parse::<f64>() {
        JsonValue::Number(num)
    } else {
        JsonValue::String(raw.to_string())
    }
}
