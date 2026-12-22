# Source me from bash: loads the repository's .env. A variable that is already set wins.
#
#   . scripts/env.sh
_env_file="$(dirname "${BASH_SOURCE[0]}")/../.env"
if [ -f "$_env_file" ]; then
  while IFS= read -r _line || [ -n "$_line" ]; do
    [[ $_line =~ ^([A-Za-z_][A-Za-z0-9_]*)=(.*)$ ]] || continue
    _name="${BASH_REMATCH[1]}" _value="${BASH_REMATCH[2]}"
    [[ $_value =~ ^\"(.*)\"$ || $_value =~ ^\'(.*)\'$ ]] && _value="${BASH_REMATCH[1]}"
    [ -n "${!_name+x}" ] || export "$_name=$_value"
  done < "$_env_file"
fi
unset _env_file _line _name _value

# need NAME...: stop unless every variable has a value.
need() {
  local name
  for name in "$@"; do
    [ -n "${!name:-}" ] || { echo "$name is not set; add it to .env (see .env.example)" >&2; exit 1; }
  done
}
