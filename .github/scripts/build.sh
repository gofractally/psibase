#!/usr/bin/env bash
set -e

usage() {
  echo "Usage: $0 [-e] WORKSPACE_ROOT BUILDER_IMAGE UBUNTU_BUILD_VER" >&2
  echo "  -e  Run Playwright e2e tests (ctest -L e2e)" >&2
  exit 1
}

RUN_E2E=false
while getopts ":e" opt; do
  case "$opt" in
    e) RUN_E2E=true ;;
    \?) usage ;;
  esac
done
shift $((OPTIND - 1))

if [[ $# -ne 3 ]]; then
  usage
fi

WORKSPACE_ROOT=$1
BUILDER_IMAGE=$2
UBUNTU_BUILD_VER=$3

if [ -z "$WORKSPACE_ROOT" ]; then
  echo "Error: WORKSPACE_ROOT is not set."
  exit 1
fi

if [ -z "$BUILDER_IMAGE" ]; then
  echo "Error: BUILDER_IMAGE is not set."
  exit 1
fi

if [ -z "$UBUNTU_BUILD_VER" ]; then
  echo "Error: UBUNTU_BUILD_VER is not set."
  exit 1
fi

cd ${WORKSPACE_ROOT}
git submodule update --init --recursive
export CCACHE_DIR=${WORKSPACE_ROOT}/.caches/ccache
export SCCACHE_DIR=${WORKSPACE_ROOT}/.caches/sccache
export CCACHE_CONFIGPATH=${WORKSPACE_ROOT}/ccache.conf
echo max_size = 600M >${WORKSPACE_ROOT}/ccache.conf
echo log_file = ${WORKSPACE_ROOT}/ccache.log >>${WORKSPACE_ROOT}/ccache.conf
export SCCACHE_IDLE_TIMEOUT=0
export SCCACHE_CACHE_SIZE=1G
export RUSTC_WRAPPER=sccache
# (Note for cargo-generate to be happy) Ensure there's a $USER environment variable set with username corresponding to the uid of the user running the container
DOCKER="docker run --rm \
  -v ${WORKSPACE_ROOT}:${WORKSPACE_ROOT} \
  -w ${WORKSPACE_ROOT} \
  -e CCACHE_DIR \
  -e CCACHE_CONFIGPATH \
  -e SCCACHE_DIR \
  -e SCCACHE_IDLE_TIMEOUT \
  -e SCCACHE_CACHE_SIZE \
  -e RUSTC_WRAPPER \
  -e WASM_PACK_CACHE=${WORKSPACE_ROOT}/.caches/wasm-pack \
  -e CARGO_COMPONENT_CACHE_DIR=${WORKSPACE_ROOT}/.caches/cargo-component \
  -e USER \
  --user $(id -u):$(id -g) \
  ${BUILDER_IMAGE}"

if ! docker image inspect "${BUILDER_IMAGE}" >/dev/null 2>&1; then
  docker pull "${BUILDER_IMAGE}"
else
  echo "Using local image ${BUILDER_IMAGE}"
fi

echo "===== ccache  ====="
${DOCKER} ccache -s
echo "===== sccache ====="
${DOCKER} sccache -s
echo "===== build start ====="
mkdir -p build
${DOCKER} bash -c "cd build && cmake -DCMAKE_BUILD_TYPE=Release -DBUILD_DEBUG_WASM=no -DCMAKE_CXX_COMPILER_LAUNCHER=ccache -DCMAKE_C_COMPILER_LAUNCHER=ccache .."
${DOCKER} bash -c "cd build && make -j $(nproc) && ( echo '===== sccache ====='; sccache -s; echo '===== ccache ====='; ccache -s )"
echo =====
${DOCKER} bash -c "cd rust && cargo build --target-dir ../build/rust --release"
echo =====
${DOCKER} bash -c "cd build && ctest --output-on-failure -j $(nproc) --timeout 600 -LE e2e"
if [ "$RUN_E2E" = true ]; then
  echo "===== e2e ====="
  ${DOCKER} bash -c "cd build && ctest --output-on-failure --timeout 600 -L e2e"
fi
echo =====
ls -la ${WORKSPACE_ROOT}
ls -la ${WORKSPACE_ROOT}/build/doc
echo =====
${DOCKER} bash -c "cd build && cpack -G TGZ -D CPACK_PACKAGE_FILE_NAME=psidk-ubuntu-${UBUNTU_BUILD_VER}"
echo =====
${DOCKER} bash -c "cd build && mv book psidk-book && tar czf ../psidk-book.tar.gz psidk-book"
echo =====
if [[ -n "$(git status --porcelain --untracked-files=all)" ]]; then
  echo "Build left the working tree dirty:"
  git status --short --untracked-files=all
  exit 1
fi
${DOCKER} bash -c "cargo generate -p ./package-templates/ --destination ./packages/user/ --init -v --allow-commands --name Buildtest --silent basic-01 ; cd packages/user/Buildtest && ${WORKSPACE_ROOT}/build/rust/release/cargo-psibase package"
