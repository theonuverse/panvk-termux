/* Force-included by build.sh: the CTS calls glibc's __assert_fail; bionic has __assert2. */
#include <assert.h>
#define __assert_fail(e, f, l, fn) __assert2(f, l, fn, e)
