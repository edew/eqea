// The engine side of a cgame module, for the tests: the variadic syscall
// entry point the module gets from dllEntry (as code/qcommon/vm.c's
// VM_DllSyscall: 16 intptr_t arguments, extra ones thrown away), which
// hands the arguments to the test's handler, and vmMain calls that a
// G_ERROR can abandon with longjmp, as the engine's Com_Error does (copied from q3ref-game, renamed q3rc_).
#include <setjmp.h>
#include <stdarg.h>
#include <stdint.h>

#define MAX_ARGS 16
#define MAX_DEPTH 8

typedef intptr_t (*q3rc_handler_t)(intptr_t *args);
typedef intptr_t (*q3rc_vmmain_t)(int, int, int, int, int, int, int, int, int, int, int, int, int);

static q3rc_handler_t handler;
static jmp_buf frames[MAX_DEPTH];
static int depth;

void q3rc_set_handler(q3rc_handler_t h) {
	handler = h;
}

intptr_t q3rc_syscall(intptr_t arg, ...) {
	intptr_t args[MAX_ARGS];
	va_list ap;
	int i;

	args[0] = arg;
	va_start(ap, arg);
	for (i = 1; i < MAX_ARGS; i++) {
		args[i] = va_arg(ap, intptr_t);
	}
	va_end(ap);
	return handler(args);
}

// Calls vmMain(args[0..13]); returns 0 and the result in *ret, or 1 if
// q3rc_abort ended the call.
int q3rc_call(q3rc_vmmain_t vmMain, const int *args, intptr_t *ret) {
	if (depth == MAX_DEPTH) {
		return 2;
	}
	if (setjmp(frames[depth])) {
		return 1;
	}
	depth++;
	*ret = vmMain(args[0], args[1], args[2], args[3], args[4], args[5], args[6], args[7], args[8],
		args[9], args[10], args[11], args[12]);
	depth--;
	return 0;
}

// Abandons the innermost q3rc_call (from inside a syscall: G_ERROR).
void q3rc_abort(void) {
	depth--;
	longjmp(frames[depth], 1);
}
