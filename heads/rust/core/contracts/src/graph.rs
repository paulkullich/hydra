//! A graph reader supplies the exact branch and revision it selected.
//! Consumers check the pin, entry point and content digest before evaluation.
use super::{Bundle, Error, MAX_BYTES};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Checked {
    branch: String,
    revision: String,
    entry: String,
    id: String,
    bundle: Bundle,
}

pub fn decode(bytes: &[u8], branch: &str, pin: &str, entry: &str) -> Result<Bundle, Error> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    let checked: Checked = serde_json::from_slice(bytes).map_err(|_| Error::Malformed)?;
    if checked.branch != branch || checked.revision != pin || checked.entry != entry {
        return Err(Error::Stale);
    }
    if !checked.bundle.terms.contains_key(entry) {
        return Err(Error::Schema);
    }
    checked.bundle.verify(&checked.id)?;
    Ok(checked.bundle)
}
