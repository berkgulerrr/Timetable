// A small CSV reader and writer, enough for the files this program writes.
// Written by hand to keep the project free of dependencies (the `csv` crate
// would be the usual choice).
//
// Rules (RFC 4180): a field that contains the separator, a quote or a line
// break is wrapped in quotes, and a quote inside it is written twice.

/// One field, quoted only when it needs to be
pub(crate) fn escape(field: &str, separator: char) -> String {
    if field.contains([separator, '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

/// One line of fields, ending with a line break
pub(crate) fn line<S: AsRef<str>>(fields: &[S], separator: char) -> String {
    let mut out = fields
        .iter()
        .map(|f| escape(f.as_ref(), separator))
        .collect::<Vec<_>>()
        .join(&separator.to_string());
    out.push_str("\r\n");
    out
}

/// Splits CSV text into records. Each record keeps the line number it
/// started on, so error messages can point at it.
pub(crate) fn parse(text: &str, separator: char) -> Result<Vec<(usize, Vec<String>)>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text); // Excel's BOM
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut line_no = 1;
    let mut record_line = 1;
    let mut chars = text.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => in_quotes = false,
                '\n' => {
                    line_no += 1;
                    field.push(c);
                }
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => in_quotes = true,
            c if c == separator => record.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                record.push(std::mem::take(&mut field));
                push_record(&mut records, std::mem::take(&mut record), record_line);
                line_no += 1;
                record_line = line_no;
            }
            _ => field.push(c),
        }
    }
    if in_quotes {
        return Err(format!("line {record_line}: a quoted field is never closed."));
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        push_record(&mut records, record, record_line);
    }
    Ok(records)
}

/// Blank lines are skipped
fn push_record(records: &mut Vec<(usize, Vec<String>)>, record: Vec<String>, line: usize) {
    let blank = record.len() == 1 && record[0].trim().is_empty();
    if !blank {
        records.push((line, record));
    }
}
