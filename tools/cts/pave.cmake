# CTS build target "pave" for the Fedora guest: the default Linux target without GLX (which would need
# libglvnd-devel), with Vulkan WSI on Wayland, XCB and Xlib. build-guest.sh puts it in targets/pave/.
set(DEQP_TARGET_NAME "Pave guest")
set(DEQP_SUPPORT_GLX OFF)
set(DEQP_USE_X11 ON)
set(DEQP_USE_XCB ON)
set(DEQP_USE_WAYLAND ON)
set(CMAKE_MODULE_PATH ${CMAKE_MODULE_PATH} "${CMAKE_SOURCE_DIR}/targets/default")
find_package(X11 REQUIRED)
find_package(XCB REQUIRED)
find_package(Wayland REQUIRED)
set(DEQP_PLATFORM_LIBRARIES ${X11_LIBRARIES} ${XCB_LIBRARIES} ${WAYLAND_LIBRARIES})
include_directories(${X11_INCLUDE_DIR} ${XCB_INCLUDE_DIR} ${WAYLAND_INCLUDE_DIR})
