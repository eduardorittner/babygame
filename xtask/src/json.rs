//! Just enough JSON to write a glTF document, with keys in the order given.

pub enum Json {
    Bool(bool),
    Int(u64),
    /// A number, already formatted.
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn object<'a>(fields: impl IntoIterator<Item = (&'a str, Json)>) -> Json {
        Json::Object(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }

    pub fn string(s: &str) -> Json {
        assert!(
            s.chars().all(|c| c != '"' && c != '\\' && !c.is_control()),
            "no escaping needed"
        );
        Json::String(s.to_owned())
    }

    /// Rust prints the shortest text that reads back as the same float.
    pub fn f32(v: f32) -> Json {
        assert!(v.is_finite());
        Json::Number(format!("{v}"))
    }

    pub fn f64(v: f64) -> Json {
        assert!(v.is_finite());
        Json::Number(format!("{v}"))
    }

    /// Indented one space per level, ending with a newline.
    pub fn pretty(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, 0);
        out.push('\n');
        out
    }

    fn write(&self, out: &mut String, depth: usize) {
        let indent = |out: &mut String, depth: usize| {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', depth));
        };
        match self {
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(i) => out.push_str(&i.to_string()),
            Json::Number(n) => out.push_str(n),
            Json::String(s) => {
                out.push('"');
                out.push_str(s);
                out.push('"');
            }
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    out.push_str(if i == 0 { "" } else { "," });
                    indent(out, depth + 1);
                    item.write(out, depth + 1);
                }
                if !items.is_empty() {
                    indent(out, depth);
                }
                out.push(']');
            }
            Json::Object(fields) => {
                out.push('{');
                for (i, (key, value)) in fields.iter().enumerate() {
                    out.push_str(if i == 0 { "" } else { "," });
                    indent(out, depth + 1);
                    out.push('"');
                    out.push_str(key);
                    out.push_str("\": ");
                    value.write(out, depth + 1);
                }
                if !fields.is_empty() {
                    indent(out, depth);
                }
                out.push('}');
            }
        }
    }
}
