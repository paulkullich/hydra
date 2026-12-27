use crate::V;

fn joined(values: impl Iterator<Item = String>) -> String {
    values.collect::<Vec<_>>().join(", ")
}

pub fn show(v: &V) -> String {
    match v {
        V::Unit => "unit".into(),
        V::Bool(b) => b.to_string(),
        V::Text(s) => format!("{s:?}"),
        V::Int32(n) => n.to_string(),
        V::Int64(n) => format!("{n}:int64"),
        V::Bigint(n) => format!("{n}:bigint"),
        V::Float64(n) => format!("{:?}:float64", n.get()),
        V::Decimal(n) => format!("{n}:decimal"),
        V::Binary(s) => format!("binary({s:?})"),
        V::Pair(a, b) => format!("({}, {})", show(a), show(b)),
        V::List(xs) => format!("[{}]", joined(xs.iter().map(show))),
        V::Set(xs) => format!("set[{}]", joined(xs.iter().map(show))),
        V::Map(xs) => format!(
            "map[{}]",
            joined(xs.iter().map(|(k, v)| format!("{} → {}", show(k), show(v))))
        ),
        V::Optional(None) => "nothing".into(),
        V::Optional(Some(x)) => format!("just({})", show(x)),
        V::Record(name, fields) => format!(
            "record({name}){{{}}}",
            joined(fields.iter().map(|(k, v)| format!("{k} = {}", show(v))))
        ),
        V::Union(name, arm, x) => format!("inject({name}){{{arm} = {}}}", show(x)),
        V::Left(x) => format!("left({})", show(x)),
        V::Right(x) => format!("right({})", show(x)),
    }
}
