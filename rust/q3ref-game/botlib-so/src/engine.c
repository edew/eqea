/*
 * What the engine gives the botlib besides its import table: Com_Printf
 * and Com_Error (common.c), which q_shared.c's functions call. The
 * lockstep test's host says where they go (lockstep_botlib_hooks).
 *
 * Part of the GPL Quake III Arena source port, GPLv2 or later.
 */
#include <stdarg.h>
#include <stdio.h>

static void (*hook_print)(const char *msg);
static void (*hook_error)(int level, const char *msg);

void lockstep_botlib_hooks(void (*print)(const char *), void (*error)(int, const char *))
{
	hook_print = print;
	hook_error = error;
}

void Com_Printf(const char *fmt, ...)
{
	char msg[4096];
	va_list ap;
	va_start(ap, fmt);
	vsnprintf(msg, sizeof(msg), fmt, ap);
	va_end(ap);
	if (hook_print)
		hook_print(msg);
}

void Com_Error(int level, const char *fmt, ...)
{
	char msg[4096];
	va_list ap;
	va_start(ap, fmt);
	vsnprintf(msg, sizeof(msg), fmt, ap);
	va_end(ap);
	if (hook_error)
		hook_error(level, msg); /* does not return */
	for (;;) {
	}
}

/* What the Rust code calls (q3shared's com_printf! and com_error!, which
   format at the call site): the same, the message formatted. */
__attribute__((weak)) void Com_PrintString( const char *msg ) {
	Com_Printf( "%s", msg );
}

__attribute__((weak)) void Com_ErrorString( int level, const char *msg ) {
	Com_Error( level, "%s", msg );
}
