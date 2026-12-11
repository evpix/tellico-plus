#!/usr/bin/env bash
#
# build-appimage.sh — build Tellico-Plus as a portable AppImage
#
# Usage:
#   ./build-appimage.sh [build-dir] [output-dir]
#
# Requires: git, cmake (>= 3.16), ninja (or make), gcc/g++, curl, strip,
# Qt6 + KF6 development packages (see install-build-deps.sh), linuxdeploy
# and its Qt plugin, and mksquashfs.
# extra-cmake-modules (ECM) >= 6.0.0 is required by the top CMakeLists.txt;
# if it is not installed, this script builds it from source automatically
# (see step 0) - no root rights needed.
#
# The script:
#   1. configures and builds Tellico-Plus out-of-tree
#   2. installs it into a staging AppDir (usr/ layout)
#   3. wraps it with linuxdeploy to produce a self-contained AppImage
#
set -euo pipefail

# ---------------------------------------------------------------------------
# configuration
# ---------------------------------------------------------------------------
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILD_DIR="${1:-${ROOT_DIR}/build-appimage}"
OUTPUT_DIR="${2:-${ROOT_DIR}/appimage-out}"
APP_NAME="tellico"
APP_EXEC="tellico"
APP_ICON="tellico"
APP_CATEGORY="Office;Database;"
# minimum base system for the bundle (Ubuntu 22.04 is the oldest common base
# with Qt6/KF6; the resulting image runs on anything equal or newer)
APP_DESKTOP="${ROOT_DIR}/org.kde.tellico.desktop"

LINUXDEPLOY_VERSION="1-alpha-20250106-1"   # linuxdeploy AppImage release tag
LINUXDEPLOY_QT_VERSION="1-alpha"           # linuxdeploy-plugin-qtb6 branch tag

# ---------------------------------------------------------------------------
# helpers
# ---------------------------------------------------------------------------
say()  { printf '\033[1;32m==>\033[0m %s\n' "$*"; }
die()  { printf '\033[1;31mERROR:\033[0m %s\n' "$*" >&2; exit 1; }

command -v cmake    >/dev/null 2>&1 || die "cmake is not installed"
command -v ninja   >/dev/null 2>&1 || command -v make >/dev/null 2>&1 || die "ninja or make is not installed"
command -v curl    >/dev/null 2>&1 || die "curl is not installed"
command -v strip    >/dev/null 2>&1 || die "strip is not installed"

if   command -v ninja >/dev/null 2>&1; then CMAKE_GENERATOR="Ninja"; MAKE="ninja"
else CMAKE_GENERATOR="Unix Makefiles"; MAKE="make -j$(nproc)"
fi

# ---------------------------------------------------------------------------
# 0. make sure extra-cmake-modules (ECM) >= 6.0.0 is available
#
# Tellico's CMakeLists.txt opens with:
#     find_package(ECM 6.0.0 REQUIRED NO_MODULE)
# Without ECM configure dies with:
#     Could not find a package configuration file provided by "ECM"
# Distro packages: extra-cmake-modules (apt), extra-cmake-modules (dnf),
# extra-cmake-modules (pacman), extra-cmake-modules (zypper).
# If no usable ECM is installed, build it from source automatically -
# it is a plain CMake project with no other dependencies, so this always
# works, even on distros that do not ship KF6 yet (Debian 12, Ubuntu 22.04).
# ---------------------------------------------------------------------------
ECM_MIN_VERSION="6.0.0"
ECM_VERSION="6.30.0"                       # latest stable release
ECM_SRC_DIR="${ROOT_DIR}/build-ecm/extra-cmake-modules-${ECM_VERSION}"
ECM_INSTALL_PREFIX="${ECM_INSTALL_PREFIX:-${ROOT_DIR}/build-ecm/install}"

ecm_usable() {
  # exact probe: a minimal project doing the same find_package() as Tellico,
  # so an ECM older than 6.0.0 (e.g. a KF5-era one) correctly counts as "not usable"
  local probe
  probe="$(mktemp -d)"
  printf '%s\n' \
    'cmake_minimum_required(VERSION 3.16)' \
    'project(ecm_probe)' \
    'find_package(ECM 6.0.0 REQUIRED NO_MODULE)' \
    > "${probe}/CMakeLists.txt"
  if cmake -S "${probe}" -B "${probe}/build" >/dev/null 2>&1; then
    rm -rf "${probe}"
    return 0
  fi
  rm -rf "${probe}"
  return 1
}

if ! ecm_usable; then
  if [ -f "${ECM_INSTALL_PREFIX}/share/ECM/cmake/ECMConfig.cmake" ]; then
    say "Using previously built ECM in ${ECM_INSTALL_PREFIX}"
  else
    say "ECM >= ${ECM_MIN_VERSION} not found - building it from source"
    command -v git >/dev/null 2>&1 || die "git is not installed (needed to fetch ECM)"
    mkdir -p "${ROOT_DIR}/build-ecm"
    if [ ! -d "${ECM_SRC_DIR}" ]; then
      # release tarball first, git tag as fallback
      if curl -fsSL -o "${ROOT_DIR}/build-ecm/ecm.tar.xz" \
           "https://download.kde.org/stable/frameworks/${ECM_VERSION%.*}/extra-cmake-modules-${ECM_VERSION}.tar.xz"; then
        tar -xJf "${ROOT_DIR}/build-ecm/ecm.tar.xz" -C "${ROOT_DIR}/build-ecm"
      else
        git clone --depth 1 --branch "v${ECM_VERSION}" \
          https://invent.kde.org/frameworks/extra-cmake-modules.git "${ECM_SRC_DIR}"
      fi
    fi
    cmake -S "${ECM_SRC_DIR}" -B "${ECM_SRC_DIR}/build" \
          -DCMAKE_INSTALL_PREFIX="${ECM_INSTALL_PREFIX}" \
          -DBUILD_TESTING=OFF -DBUILD_QCH=OFF
    cmake --build "${ECM_SRC_DIR}/build"
    # the prefix lives inside the source tree, no root rights needed
    cmake --install "${ECM_SRC_DIR}/build"
    say "ECM ${ECM_VERSION} installed into ${ECM_INSTALL_PREFIX}"
  fi
  # inject the prefix into every later cmake call
  CMAKE_ARGS_EXTRA="-DCMAKE_PREFIX_PATH=${ECM_INSTALL_PREFIX}"
  export CMAKE_PREFIX_PATH="${ECM_INSTALL_PREFIX}${CMAKE_PREFIX_PATH:+:${CMAKE_PREFIX_PATH}}"
else
  say "ECM found on the system"
  CMAKE_ARGS_EXTRA=""
fi

# ---------------------------------------------------------------------------
# 1. build
# ---------------------------------------------------------------------------
say "Configuring build in ${BUILD_DIR}"
cmake -S "${ROOT_DIR}" -B "${BUILD_DIR}" -G "${CMAKE_GENERATOR}" \
      ${CMAKE_ARGS_EXTRA} \
      -DCMAKE_BUILD_TYPE=Release \
      -DCMAKE_INSTALL_PREFIX="/usr" \
      -DBUILD_TESTING=OFF

say "Building (this may take a while)"
${MAKE} -C "${BUILD_DIR}"

# ---------------------------------------------------------------------------
# 2. staging AppDir
# ---------------------------------------------------------------------------
APPDIR="${BUILD_DIR}/AppDir"
rm -rf "${APPDIR}"
mkdir -p "${APPDIR}"

say "Installing Tellico into ${APPDIR}"
DESTDIR="${APPDIR}" ${MAKE} -C "${BUILD_DIR}" install

# make all paths relative
if [ -f "${APPDIR}/usr/share/metainfo/org.kde.tellico.appdata.xml" ]; then
  install -D -m0644 "${APPDIR}/usr/share/metainfo/org.kde.tellico.appdata.xml" \
                    "${APPDIR}/usr/share/metainfo/${APP_NAME}.appdata.xml" 2>/dev/null || true
fi

# linuxdeploy wants the desktop file named after the executable
if [ -f "${APP_DESKTOP}" ]; then
  install -D -m0644 "${APP_DESKTOP}" "${APPDIR}/${APP_NAME}.desktop"
fi

# ---------------------------------------------------------------------------
# 3. linuxdeploy
# ---------------------------------------------------------------------------
say "Fetching linuxdeploy and the Qt plugin"
mkdir -p "${OUTPUT_DIR}"

LINUXDEPLOY="${OUTPUT_DIR}/linuxdeploy.AppImage"
if [ ! -x "${LINUXDEPLOY}" ]; then
  curl -L --fail -o "${LINUXDEPLOY}" \
    "https://github.com/linuxdeploy/linuxdeploy/releases/download/${LINUXDEPLOY_VERSION}/linuxdeploy-x86_64.AppImage"
  chmod +x "${LINUXDEPLOY}"
fi

LINUXDEPLOY_QT="${OUTPUT_DIR}/linuxdeploy-plugin-qt.AppImage"
if [ ! -x "${LINUXDEPLOY_QT}" ]; then
  curl -L --fail -o "${LINUXDEPLOY_QT}" \
    "https://github.com/linuxdeploy/linuxdeploy-plugin-qt/releases/download/${LINUXDEPLOY_QT_VERSION}/linuxdeploy-plugin-qt-x86_64.AppImage"
  chmod +x "${LINUXDEPLOY_QT}"
fi
export PATH="${OUTPUT_DIR}:${PATH}"

say "Packaging AppDir with linuxdeploy"
OUTPUT="${OUTPUT_DIR}" "${LINUXDEPLOY}" --appdir "${APPDIR}" \
  --desktop-file "${APPDIR}/${APP_NAME}.desktop" \
  --icon-file "${ROOT_DIR}/icons/128-apps-tellico.png" \
  --executable "${APPDIR}/usr/bin/${APP_EXEC}" \
  --output appimage

# linuxdeploy writes the image into the CWD and names it after the desktop file
shopt -s nullglob
for img in "${APP_NAME}"-x86_64.AppImage Tellico-x86_64.AppImage tellico-x86_64.AppImage; do
  if [ -f "${img}" ]; then
    mv -f "${img}" "${OUTPUT_DIR}/"
  fi
done
shopt -u nullglob

say "Done. AppImage is in ${OUTPUT_DIR}/"
ls -lh "${OUTPUT_DIR}"/*.AppImage
