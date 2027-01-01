#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../.."
mysql_version=${MYSQL_TEST_VERSION:-8.4}
fixture_dir=$(mktemp -d)
container=""
cleanup() {
    if [[ -n "$container" ]]; then
        docker stop "$container" >/dev/null 2>&1 || true
    fi
    rm -rf "$fixture_dir"
}
trap cleanup EXIT

# Disposable test-only trust root and server certificate. Only localhost is valid.
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj '/CN=RowBeacon fixture CA' \
    -keyout "$fixture_dir/ca.key" -out "$fixture_dir/ca.crt" 2>/dev/null
openssl req -newkey rsa:2048 -nodes -subj '/CN=localhost' \
    -keyout "$fixture_dir/server.key" -out "$fixture_dir/server.csr" 2>/dev/null
printf '%s\n' 'subjectAltName=DNS:localhost' 'extendedKeyUsage=serverAuth' > "$fixture_dir/server.ext"
openssl x509 -req -in "$fixture_dir/server.csr" -CA "$fixture_dir/ca.crt" -CAkey "$fixture_dir/ca.key" \
    -CAcreateserial -days 1 -extfile "$fixture_dir/server.ext" -out "$fixture_dir/server.crt" 2>/dev/null
# The container's mysql user needs to read the mounted test key. Keep the CA key private.
chmod 0644 "$fixture_dir/server.key"

container=$(docker run --rm -d --publish 127.0.0.1::3306 \
    -e MYSQL_ROOT_PASSWORD=rowbeacon_fixture_root -e MYSQL_DATABASE=rowbeacon_test \
    -e MYSQL_USER=rowbeacon_test -e MYSQL_PASSWORD=rowbeacon_test \
    -v "$PWD/tests/mysql/init.sql:/docker-entrypoint-initdb.d/01-init.sql:ro" \
    -v "$fixture_dir/ca.crt:/fixture-ca.crt:ro" \
    -v "$fixture_dir/server.key:/fixture-server.key:ro" \
    -v "$fixture_dir/server.crt:/fixture-server.crt:ro" \
    "mysql:$mysql_version" --ssl-ca=/fixture-ca.crt --ssl-cert=/fixture-server.crt --ssl-key=/fixture-server.key)

for attempt in $(seq 1 120); do
    if docker exec "$container" mysqladmin ping -h 127.0.0.1 --silent; then
        break
    fi
    if [[ "$attempt" == 120 ]]; then
        docker logs "$container"
        exit 1
    fi
    sleep 1
done

address=$(docker port "$container" 3306/tcp)
port=${address##*:}
export ROWBEACON_MYSQL_URL="mysql://rowbeacon_test:rowbeacon_test@127.0.0.1:$port/rowbeacon_test?ssl-mode=disabled"
export ROWBEACON_MYSQL_READONLY_URL="mysql://rowbeacon_reader:rowbeacon_reader@127.0.0.1:$port/rowbeacon_test?ssl-mode=disabled"
export ROWBEACON_MYSQL_TLS_URL="mysql://rowbeacon_test:rowbeacon_test@localhost:$port/rowbeacon_test?ssl-mode=verify-identity"
export SSL_CERT_FILE="$fixture_dir/ca.crt"
cargo test --locked --manifest-path src-tauri/Cargo.toml --lib database::adapters::mysql::tests "$@"
