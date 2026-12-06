#!/bin/sh
set -eu

repo=${REPO:-$(cd "$(dirname "$0")/../.." && pwd)}
log_file=${LOG_FILE:?LOG_FILE is required}

export JWT_SECRET="$(openssl rand -hex 32)"
export TOKEN_ENC_PASSWORD="$(openssl rand -hex 16)"
export TOKEN_ENC_SALT="$(openssl rand -hex 16)"
export GOOGLE_CLIENT_ID=eval-not-used
export GOOGLE_CLIENT_SECRET=eval-not-used
export SESSION_COOKIE_SECURE=false SEARCH_SCHEMA_MANAGEMENT_ENABLED=${SEARCH_SCHEMA_MANAGEMENT_ENABLED:-true} SEARCH_SEMANTIC_ENABLED=false
export TASKFLOW_DEMO_MAX_SESSIONS_PER_IP=100000
export JPA_SHOW_SQL=false LOG_LEVEL_APP=INFO LOG_LEVEL_SQL=WARN LOG_LEVEL_SQL_BIND=WARN
export LOGGING_PATTERN_CONSOLE="%d{yyyy-MM-dd'T'HH:mm:ss'Z',UTC} %-5level %replace(%replace(%thread){'(?U)[\\s\\p{Cntrl}/]+','_'}/){'^/\$',''}%logger{36} : %msg%replace( traceId=%X{traceId}){' traceId=\$', ''}%.-2000replace(%replace( | %rEx{12}){'\\s*\\R\\s*', ' | '}){'( \\| )+\$', ''}%n%nopex"

cd "$repo"
exec ./gradlew bootRun -q >"$log_file" 2>&1
