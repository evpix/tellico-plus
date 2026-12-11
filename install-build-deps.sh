#!/usr/bin/env bash
#
# install-build-deps.sh — install the packages needed to build Tellico-Plus
# (Qt6 + KDE Frameworks 6 stack), including extra-cmake-modules >= 6.0.0.
#
# Usage:
#   sudo ./install-build-deps.sh          # install distro packages
#   ./install-build-deps.sh --ecm-only    # only bootstrap ECM from source
#                                       (no root needed if --prefix is writable)
#
# Supported: apt (Debian/Ubuntu/Mint), dnf (Fedora), pacman (Arch),
# zypper (openSUSE). Anything else: the script prints the package list and
# exits, so you can map the names to your package manager.
#
set -euo pipefail

ECM_VERSION="6.30.0"     # latest stable extra-cmake-modules at the time of writing
ECM_PREFIX="${ECM_PREFIX:-/usr/local}"

say() { printf '\033[1;32m==>\033[0m %s\n' "$*"; }
die() { printf '\033[1;31mERROR:\033[0m %s\n' "$*" >&2; exit 1; }

# ---------------------------------------------------------------------------
# 1. bootstrap extra-cmake-modules from source (no root required when the
#    prefix is writable; works on any distribution)
# ---------------------------------------------------------------------------
install_ecm_from_source() {
  command -v cmake >/dev/null 2>&1 || die "cmake is not installed (install it first: apt install cmake / dnf install cmake / pacman -S cmake)"
  command -v git  >/dev/null 2>&1 || die "git is not installed"
  say "Building extra-cmake-modules ${ECM_VERSION} from source into ${ECM_PREFIX}"
  local tmp
  tmp="$(mktemp -d)"
  trap 'rm -rf "${tmp}"' EXIT

  # try the release tarball first, fall back to the git tag
  if curl -fsSL -o "${tmp}/ecm.tar.xz" \
       "https://download.kde.org/stable/frameworks/${ECM_VERSION%.*}/extra-cmake-modules-${ECM_VERSION}.tar.xz"; then
    tar -xJf "${tmp}/ecm.tar.xz" -C "${tmp}"
    cd "${tmp}/extra-cmake-modules-${ECM_VERSION}"
  elif git clone --depth 1 --branch "v${ECM_VERSION}" \
       https://invent.kde.org/frameworks/extra-cmake-modules.git "${tmp}/ecm"; then
    cd "${tmp}/ecm"
  else
    die "Could not download extra-cmake-modules ${ECM_VERSION} (tarball and git both failed). Check your internet connection."
  fi

  cmake -S . -B build -DCMAKE_INSTALL_PREFIX="${ECM_PREFIX}" \
        -DBUILD_TESTING=OFF -DBUILD_QCH=OFF
  cmake --build build
  # make sure the prefix exists, then decide whether root is needed
  mkdir -p "${ECM_PREFIX}"
  if [ -w "${ECM_PREFIX}" ]; then
    cmake --install build
  else
    say "Installing ECM needs root rights for ${ECM_PREFIX} (sudo prompt may follow)"
    sudo cmake --install build
  fi

  say "ECM ${ECM_VERSION} installed under ${ECM_PREFIX}"
  case "${ECM_PREFIX}" in
    /usr|/usr/local) say "CMake will find it automatically (standard prefix)" ;;
    *) say "When configuring Tellico, pass: -DCMAKE_PREFIX_PATH=\"${ECM_PREFIX}\"" ;;
  esac
}

if [ "${1:-}" = "--ecm-only" ]; then
  install_ecm_from_source
  exit 0
fi

# ---------------------------------------------------------------------------
# 2. distro packages for the full Qt6/KF6 build stack
# ---------------------------------------------------------------------------
# NOTE: package names differ between distributions and releases; unmapped
# packages are simply skipped with a notice.
APT_PACKAGES=(
  build-essential cmake ninja-build git curl pkg-config gettext
  extra-cmake-modules
  qt6-base-dev qt6-declarative-dev qt6-webengine-dev qt6-charts-dev
  libkf6archive-dev libkf6codecs-dev libkf6completion-dev libkf6config-dev
  libkf6configwidgets-dev libkf6coreaddons-dev libkf6crash-dev
  libkf6guiaddons-dev libkf6iconthemes-dev libkf6itemmodels-dev
  libkf6i18n-dev libkf6jobwidgets-dev libkf6kio-dev libkf6solid-dev
  libkf6sonnet-dev libkf6textwidgets-dev libkf6widgetsaddons-dev
  libkf6xmlgui-dev libkf6colorscheme-dev
  libxml2-dev libxslt1-dev libpoppler-qt6-dev libexempi-dev
)
DNF_PACKAGES=(
  gcc-c++ cmake ninja-build git curl gettext
  extra-cmake-modules
  qt6-qtbase-devel qt6-qtdeclarative-devel qt6-qtwebengine-devel qt6-qtcharts-devel
  kf6-archive-devel kf6-codecs-devel kf6-completion-devel kf6-config-devel
  kf6-configwidgets-devel kf6-coreaddons-devel kf6-crash-devel
  kf6-guiaddons-devel kf6-iconthemes-devel kf6-itemmodels-devel
  kf6-i18n-devel kf6-jobwidgets-devel kf6-kio-devel kf6-solid-devel
  kf6-sonnet-devel kf6-textwidgets-devel kf6-widgetsaddons-devel
  kf6-xmlgui-devel kf6-colorscheme-devel
  libxml2-devel libxslt-devel poppler-qt6-devel exempi-devel
)
PACMAN_PACKAGES=(
  base-devel cmake ninja git curl gettext
  extra-cmake-modules
  qt6-base qt6-declarative qt6-webengine qt6-charts
  kf6-archive kf6-codecs kf6-completion kf6-config kf6-configwidgets
  kf6-coreaddons kf6-crash kf6-guiaddons kf6-iconthemes kf6-itemmodels
  kf6-i18n kf6-jobwidgets kf6-kio kf6-solid kf6-sonnet kf6-textwidgets
  kf6-widgetsaddons kf6-xmlgui kf6-colorscheme
  libxml2 libxslt poppler-qt6 exempi
)
ZYPPER_PACKAGES=(
  gcc-c++ cmake ninja git curl gettext-tools
  extra-cmake-modules
  qt6-base-devel qt6-declarative-devel qt6-webengine-devel qt6-charts-devel
  kf6-archive-devel kf6-codecs-devel kf6-completion-devel kf6-config-devel
  kf6-configwidgets-devel kf6-coreaddons-devel kf6-crash-devel
  kf6-guiaddons-devel kf6-iconthemes-devel kf6-itemmodels-devel
  kf6-i18n-devel kf6-jobwidgets-devel kf6-kio-devel kf6-solid-devel
  kf6-sonnet-devel kf6-textwidgets-devel kf6-widgetsaddons-devel
  kf6-xmlgui-devel kf6-colorscheme-devel
  libxml2-devel libxslt-devel libpoppler-qt6-devel exempi-devel
)

install_apt() {
  local to_install=() missing=()
  say "Updating package lists"
  apt-get update -qq || true
  for p in "${APT_PACKAGES[@]}"; do
    if apt-cache show "$p" >/dev/null 2>&1 || apt-cache search --names-only "^${p}$" | grep -q .; then
      to_install+=("$p")
    else
      missing+=("$p")
    fi
  done
  say "Installing: ${to_install[*]}"
  apt-get install -y "${to_install[@]}"
  if [ ${#missing[@]} -gt 0 ]; then
    say "NOTE: not found in this apt release (check for a KF6/Qt6 backports PPA): ${missing[*]}"
  fi
}

install_dnf() { dnf install -y "${DNF_PACKAGES[@]}" || die "dnf install failed - map the list above manually"; }
install_pacman() { pacman -Syu --needed --noconfirm "${PACMAN_PACKAGES[@]}"; }
install_zypper() { zypper --non-interactive install "${ZYPPER_PACKAGES[@]}"; }

[ "$(id -u)" -eq 0 ] || die "run with sudo (root) to install distro packages, or use --ecm-only"

if   command -v apt-get >/dev/null 2>&1; then install_apt
elif command -v dnf     >/dev/null 2>&1; then install_dnf
elif command -v pacman  >/dev/null 2>&1; then install_pacman
elif command -v zypper  >/dev/null 2>&1; then install_zypper
else
  cat <<'EOF'
Unknown package manager. Required software (map to your distro):

  build tools:   gcc/g++ >= 13, cmake >= 3.16, ninja or make, git, curl, gettext, pkg-config
  ECM:           extra-cmake-modules >= 6.0.0      (or run: ./install-build-deps.sh --ecm-only)
  Qt6 >= 6.5:    Core Widgets Network DBus Concurrent Xml PrintSupport Test WebEngineWidgets (+ Charts, optional)
  KF6 >= 6.0:    Archive Codecs Completion Config ConfigWidgets CoreAddons Crash GuiAddons
                 IconThemes ItemModels I18n JobWidgets KIO Solid Sonnet TextWidgets
                 WidgetsAddons XmlGui ColorScheme  (+ KF6DocTools for docs)
  libraries:     libxml2, libxslt, poppler-qt6 (optional), exempi (optional)
EOF
  exit 1
fi

# ---------------------------------------------------------------------------
# 3. final hint: if the distro ECM package is still too old or missing
#    (Debian 12 / Ubuntu 22.04 ship no ECM 6), bootstrap it from source
# ---------------------------------------------------------------------------
say "Done. If cmake still complains about ECM, run: sudo ./install-build-deps.sh --ecm-only"
