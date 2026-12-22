//! Machine settings, from the environment or the repository's `.env`.

/// Load `.env` from the current directory or a parent. A variable that is already
/// set wins. Call this first in `main`; a missing file is fine, a malformed one is not.
pub fn load() {
    if let Err(error) = dotenvy::dotenv() {
        if !error.not_found() {
            eprintln!("cannot read .env: {error}");
            std::process::exit(2);
        }
    }
}

/// The value of `name`; an empty value counts as unset.
pub fn optional(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// The value of `name`, or an error that says where to set it.
pub fn required(name: &str) -> Result<String, String> {
    optional(name).ok_or_else(|| format!("{name} is not set; add it to .env (see .env.example)"))
}
