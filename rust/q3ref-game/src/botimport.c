/*
 * The botlib's Print import (sv_bot.c's BotImport_Print) is variadic: the
 * lockstep test's host gets the formatted message.
 *
 * Part of the GPL Quake III Arena source port, GPLv2 or later.
 */
#include <stdarg.h>
#include <stdio.h>

static void (*print_cb)(int type, const char *msg);

void q3rg_botimport_set_print(void (*cb)(int, const char *))
{
	print_cb = cb;
}

void q3rg_botimport_print(int type, char *fmt, ...)
{
	char str[2048];
	va_list ap;

	va_start(ap, fmt);
	/* the engine's vsprintf, bounded */
	vsnprintf(str, sizeof(str), fmt, ap);
	va_end(ap);
	if (print_cb)
		print_cb(type, str);
}
