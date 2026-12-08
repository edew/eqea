// botlib's Print import for the lockstep test (tests/lockstep_mp.rs, for missionpack's ui), which runs
// q3botlib's precompiler for the PC_* syscalls: the text goes to a buffer
// the test takes after each call.
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

static char out[65536];
static int len;

void q3ru_mp_botlib_print(int type, char *fmt, ...) {
	va_list ap;
	int n;

	(void)type;
	if (len >= (int)sizeof(out) - 1) {
		return;
	}
	va_start(ap, fmt);
	n = vsnprintf(out + len, sizeof(out) - len, fmt, ap);
	va_end(ap);
	if (n > 0) {
		len += n;
		if (len > (int)sizeof(out) - 1) {
			len = sizeof(out) - 1;
		}
	}
}

// Copies the text printed since the last call into buf (NUL-terminated,
// at most size - 1 bytes) and returns its length.
int q3ru_mp_botlib_take(char *buf, int size) {
	int n = len < size - 1 ? len : size - 1;
	memcpy(buf, out, n);
	buf[n] = 0;
	len = 0;
	return n;
}
