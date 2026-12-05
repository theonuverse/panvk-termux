# Sourced by the run_*.sh scripts. The driver under test is the installed zenithblue-vulkan-icd-panfrost package; nothing is copied into $PREFIX.
export VK_DRIVER_FILES=$PREFIX/share/vulkan/icd.d/panfrost_icd.aarch64.json
export VK_ICD_FILENAMES=$VK_DRIVER_FILES
# No PANVK_* switches: the suite tests the driver's defaults (dma-bufs since package 26.3.1-2).
unset PANVK_KBASE_DRI3
