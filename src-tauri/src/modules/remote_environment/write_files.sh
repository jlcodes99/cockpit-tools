set -eu
umask 077
decode_b64() {
  if printf '%s' "$1" | base64 -d 2>/dev/null; then
    return 0
  fi
  printf '%s' "$1" | base64 -D
}
expand_tilde() {
  case "$1" in
    "~") printf '%s' "$HOME" ;;
    "~/"*) printf '%s' "$HOME/${1#\~/}" ;;
    *) printf '%s' "$1" ;;
  esac
}
hash_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    digest="$(sha256sum "$1")" || return 1
  else
    digest="$(shasum -a 256 "$1")" || return 1
  fi
  printf '%s' "${digest%% *}"
}
# Each stage is private and on the same filesystem as its target. Keep the
# argument list intact for the exit trap even while commit shifts its own args.
committed=0
finish() {
  result=$?
  trap - EXIT
  trap '' HUP INT TERM
  set +e
  while [ "$#" -ge 3 ]; do
    stage=$1 target=$2
    shift 3
    if [ "$committed" = 0 ] && [ -f "$stage/ready" ] && [ ! -f "$stage/new" ]; then
      if [ -e "$stage/old" ] || [ -L "$stage/old" ]; then
        mv -f -- "$stage/old" "$target"
      else
        rm -f -- "$target"
      fi
      if [ "$?" -ne 0 ]; then
        printf 'remote rollback failed, recovery directory: %s\n' "$stage" >&2
        result=6
        continue
      fi
    fi
    rm -rf -- "$stage" || result=7
  done
  exit "$result"
}
commit() {
  i=0
  while [ "$#" -ge 3 ]; do
    stage=$1 target=$2 expected=$3
    shift 3
    mv -f -- "$stage/new" "$target"
    actual="$(hash_file "$target")"
    [ "$actual" = "$expected" ] || exit 5
    printf 'VERIFIED\t%s\t%s\n' "$i" "$actual"
    i=$((i+1))
  done
}
set --
trap 'finish "$@"' EXIT
trap 'exit 1' HUP INT TERM
while IFS='	' read -r idx mode expected path_b64 content_b64; do
  [ -n "$idx" ] || continue
  raw_path="$(decode_b64 "$path_b64")"
  target="$(expand_tilde "$raw_path")"
  parent="$(dirname -- "$target")"
  mkdir -p -- "$parent"
  [ ! -d "$target" ]
  stage="$(mktemp -d "$parent/.cockpit-remote-sync.XXXXXXXX")"
  set -- "$@" "$stage" "$target" "$expected"
  decode_b64 "$content_b64" > "$stage/new"
  chmod "$mode" "$stage/new"
  actual="$(hash_file "$stage/new")"
  [ "$actual" = "$expected" ] || exit 5
  if [ -e "$target" ] || [ -L "$target" ]; then
    cp -pP -- "$target" "$stage/old"
  fi
  : > "$stage/ready"
done <<'__COCKPIT_REMOTE_WRITE__'
__UPLOAD_ROWS____COCKPIT_REMOTE_WRITE__
(commit "$@")
committed=1
