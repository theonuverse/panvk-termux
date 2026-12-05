# Sourced by the run_*.sh scripts. The driver under test is the installed zenithblue-vulkan-icd-panfrost package; nothing is copied into $PREFIX.
export VK_DRIVER_FILES=$PREFIX/share/vulkan/icd.d/panfrost_icd.aarch64.json
export VK_ICD_FILENAMES=$VK_DRIVER_FILES
# Required until the driver uses dma-bufs by default; without it every frame is copied by the CPU.
export PANVK_KBASE_DRI3=1
