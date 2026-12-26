#!/bin/bash
set -eu
if [[ $# == 2 && $1 == --developer-id && -n $2 ]]; then
    export ARK_DEVELOPER_ID="$2"
elif [[ $# != 0 ]]; then
    echo "Usage: \"./Linje Layout/build.sh\" [--developer-id IDENTITY]" >&2
    exit 2
fi
exec "$(dirname "$0")/../build.sh" "Linje Layout"
