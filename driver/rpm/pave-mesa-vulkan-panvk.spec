# PanVK with the kbase back-end: upstream Mesa at driver/mesa.lock plus driver/patches.
# Built by scripts/driver/rpm.sh, which makes the source tarball and passes the pave_* macros.
# Only the Vulkan driver is packaged, under its own libdir: Fedora's Mesa stays as it is.

# Mesa breaks with Fedora's default LTO flags; no debuginfo, to fit the build on a phone.
%global _lto_cflags %{nil}
%global debug_package %{nil}
%global source_date_epoch_from_changelog 0

Name:           pave-mesa-vulkan-panvk
Version:        %{pave_version}
Release:        1.pave%{pave_release}%{?dist}
Summary:        PanVK Vulkan driver for Mali GPUs on Arm's kbase kernel driver
License:        MIT
URL:            https://github.com/theonuverse/panvk-termux
Source0:        mesa-pave.tar.xz
Source1:        README.md
Source2:        patches.txt

# kbase_kmod.c uses arm64 instructions.
ExclusiveArch:  aarch64

BuildRequires:  gcc gcc-c++ clang lld meson ninja-build pkgconf-pkg-config cmake bison flex
BuildRequires:  python3-mako python3-pyyaml python3-ply python3-packaging
BuildRequires:  llvm-devel clang-devel libclc spirv-llvm-translator-devel
BuildRequires:  spirv-tools spirv-tools-devel spirv-headers-devel glslang
BuildRequires:  rust cargo bindgen-cli
BuildRequires:  libdrm-devel wayland-devel wayland-protocols-devel
BuildRequires:  libxcb-devel libX11-devel libxshmfence-devel libXrandr-devel libXext-devel libXfixes-devel
BuildRequires:  libzstd-devel zlib-ng-compat-devel expat-devel
BuildRequires:  vulkan-headers vulkan-loader-devel
Requires:       vulkan-loader

%description
Mesa's PanVK Vulkan driver with a kbase back-end, so that it runs on Android
kernels (for example in a proot-distro guest under Termux). It also keeps the
panthor back-end. It is installed beside Fedora's Mesa, not over it.

%prep
%autosetup -n mesa-pave
cp %{SOURCE1} %{SOURCE2} .

%build
%set_build_flags
# Meson fetches the Rust crates Mesa wraps (hashes are in subprojects/*.wrap): needs network.
meson setup redhat-linux-build . \
  --prefix=%{_prefix} --libdir=%{_lib}/pave-mesa --datadir=share/pave-mesa --sysconfdir=%{_sysconfdir} \
  --buildtype=release -Db_ndebug=true -Db_lto=false \
  -Dplatforms=wayland,x11 \
  -Dvulkan-drivers=panfrost \
  -Dpanfrost-kmds=panthor,kbase \
  -Dgallium-drivers= -Dopengl=false -Degl=disabled -Dgles1=disabled -Dgles2=disabled \
  -Dglx=disabled -Dgbm=disabled -Dllvm=enabled -Dshared-llvm=enabled \
  -Dmesa-clc=enabled -Dinstall-mesa-clc=false -Dprecomp-compiler=enabled -Dinstall-precomp-compiler=false \
  -Dpanfrost-rust=true \
  -Dvulkan-layers= -Dtools= -Dvideo-codecs= -Dbuild-tests=false \
  -Dzstd=enabled -Dlibunwind=disabled -Dvalgrind=disabled -Dlmsensors=disabled
meson compile -C redhat-linux-build %{?_smp_mflags}

%install
meson install -C redhat-linux-build --destdir %{buildroot} --no-rebuild
# Mesa's ICD file is replaced by one with our name, in the loader's own directory.
api=$(sed -n 's/.*"api_version": *"\([^"]*\)".*/\1/p' %{buildroot}%{_datadir}/pave-mesa/vulkan/icd.d/panfrost_icd.%{_arch}.json)
test -n "$api"
# Keep Mesa's drirc files: the driver reads its per-program defaults from
# %{_datadir}/pave-mesa/drirc.d (DATADIR), not from Fedora's directory.
rm -rf %{buildroot}%{_datadir}/pave-mesa/vulkan %{buildroot}%{_includedir}
test -f %{buildroot}%{_datadir}/pave-mesa/drirc.d/00-mesa-defaults.conf
test -f %{buildroot}%{_datadir}/pave-mesa/drirc.d/00-panvk-defaults.conf
mkdir -p %{buildroot}%{_datadir}/vulkan/icd.d
printf '{\n  "file_format_version": "1.0.1",\n  "ICD": { "library_path": "%%s", "api_version": "%%s" }\n}\n' \
  %{_libdir}/pave-mesa/libvulkan_panfrost.so "$api" >%{buildroot}%{_datadir}/vulkan/icd.d/pave_panvk.%{_arch}.json

%files
%license licenses/MIT
%doc README.md patches.txt
%dir %{_libdir}/pave-mesa
%{_libdir}/pave-mesa/libvulkan_panfrost.so
%dir %{_datadir}/pave-mesa
%{_datadir}/pave-mesa/drirc.d
%{_datadir}/vulkan/icd.d/pave_panvk.%{_arch}.json
