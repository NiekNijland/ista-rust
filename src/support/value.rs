use serde_json::{Map, Value};

pub(crate) type Obj = Map<String, Value>;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Fields<'a> {
    map: Option<&'a Obj>,
}

impl<'a> Fields<'a> {
    pub(crate) fn of(value: &'a Value) -> Self {
        Self {
            map: value.as_object(),
        }
    }

    fn raw(self, key: &str) -> Option<&'a Value> {
        self.map?.get(key).filter(|value| !value.is_null())
    }

    pub(crate) fn int(self, key: &str) -> i64 {
        cast_int(self.raw(key))
    }

    pub(crate) fn float(self, key: &str) -> f64 {
        cast_float(self.raw(key))
    }

    pub(crate) fn string(self, key: &str) -> String {
        cast_string(self.raw(key))
    }

    pub(crate) fn boolean(self, key: &str) -> bool {
        cast_bool(self.raw(key))
    }

    pub(crate) fn objects(self, key: &str) -> Vec<&'a Value> {
        match self.raw(key) {
            Some(Value::Array(items)) => items.iter().filter(|item| item.is_object()).collect(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn object_maps(self, key: &str) -> Vec<Obj> {
        self.objects(key)
            .into_iter()
            .filter_map(|item| item.as_object().cloned())
            .collect()
    }

    pub(crate) fn ints(self, key: &str) -> Vec<i64> {
        match self.raw(key) {
            Some(Value::Array(items)) => items.iter().filter_map(Value::as_i64).collect(),
            _ => Vec::new(),
        }
    }
}

const fn is_php_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0B' | '\x0C')
}

fn scan_number(text: &str) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let at = |index: usize| bytes.get(index).copied();
    let count_digits = |from: usize| {
        bytes
            .iter()
            .skip(from)
            .take_while(|byte| byte.is_ascii_digit())
            .count()
    };

    let start = bytes
        .iter()
        .take_while(|byte| is_php_space(char::from(**byte)))
        .count();
    let mut end = start;
    if matches!(at(end), Some(b'+' | b'-')) {
        end += 1;
    }
    let mut digit_count = count_digits(end);
    end += digit_count;
    if at(end) == Some(b'.') {
        let fraction = count_digits(end + 1);
        if digit_count + fraction > 0 {
            digit_count += fraction;
            end += 1 + fraction;
        }
    }
    if digit_count == 0 {
        return None;
    }
    if matches!(at(end), Some(b'e' | b'E')) {
        let mut exponent = end + 1;
        if matches!(at(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        let exponent_digits = count_digits(exponent);
        if exponent_digits > 0 {
            end = exponent + exponent_digits;
        }
    }
    Some((start, end))
}

fn numeric_prefix(text: &str) -> f64 {
    scan_number(text)
        .and_then(|(start, end)| text.get(start..end))
        .and_then(|number| number.parse::<f64>().ok())
        .unwrap_or(0.0)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "PHP integer casts truncate toward zero and saturate"
)]
pub(crate) fn float_to_int(value: f64) -> i64 {
    value as i64
}

#[expect(
    clippy::cast_precision_loss,
    reason = "unix timestamps, millisecond counts and sleeps stay far below 2^53"
)]
pub(crate) fn int_to_float(value: i64) -> f64 {
    value as f64
}

pub(crate) fn uint_to_float(value: u64) -> f64 {
    int_to_float(i64::try_from(value).unwrap_or(i64::MAX))
}

pub(crate) fn cast_int(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_u64().map(u64::cast_signed))
            .unwrap_or_else(|| float_to_int(n.as_f64().unwrap_or(0.0))),
        Some(Value::String(s)) => float_to_int(numeric_prefix(s)),
        Some(Value::Bool(b)) => i64::from(*b),
        _ => 0,
    }
}

pub(crate) fn cast_float(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => numeric_prefix(s),
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        _ => 0.0,
    }
}

pub(crate) fn cast_bool(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !(s.is_empty() || s == "0"),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        _ => false,
    }
}

pub(crate) fn cast_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(true)) => "1".to_owned(),
        Some(Value::Array(_) | Value::Object(_)) => "Array".to_owned(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn casts_follow_php_semantics() {
        assert_eq!(cast_int(Some(&json!("12abc"))), 12);
        assert_eq!(cast_int(Some(&json!(" 7"))), 7);
        assert_eq!(cast_int(Some(&json!("abc"))), 0);
        assert_eq!(cast_int(Some(&json!(3.9))), 3);
        assert_eq!(cast_int(Some(&json!(true))), 1);
        assert_eq!(cast_int(None), 0);
        assert!((cast_float(Some(&json!("1.5e1x"))) - 15.0).abs() < f64::EPSILON);
        assert!((cast_float(Some(&json!(true))) - 1.0).abs() < f64::EPSILON);
        assert!(!cast_bool(Some(&json!("0"))));
        assert!(cast_bool(Some(&json!("a"))));
        assert!(cast_bool(Some(&json!([1]))));
        assert!(!cast_bool(Some(&json!({}))));
        assert_eq!(cast_string(Some(&json!(123))), "123");
        assert_eq!(cast_string(Some(&json!(true))), "1");
        assert_eq!(cast_string(Some(&json!(false))), "");
        assert_eq!(cast_string(Some(&json!([1]))), "Array");
    }

    #[test]
    fn fields_treat_null_and_wrong_shapes_as_missing() {
        let value = json!({"a": null, "d": [1, "x", 3], "e": [{"k": 1}, 2]});
        let fields = Fields::of(&value);

        assert_eq!(fields.int("a"), 0);
        assert_eq!(fields.ints("d"), vec![1, 3]);
        assert_eq!(fields.objects("e").len(), 1);
        assert_eq!(fields.object_maps("e").len(), 1);
        assert_eq!(fields.objects("a").len(), 0);
        assert_eq!(Fields::of(&json!(3)).string("a"), "");
    }
}
