/*
===========================================================================
Copyright (C) 1999-2005 Id Software, Inc.

This file is part of Quake III Arena source code, GPL version 2 or later.
===========================================================================
*/
/* FS_Printf from files.c, which stays C: it is variadic, and stable Rust
   cannot define one. The rest of files.c is src/files.rs. */
#include "q_shared.h"
#include "qcommon.h"

void QDECL FS_Printf( fileHandle_t h, const char *fmt, ... ) {
	va_list		argptr;
	char		msg[MAXPRINTMSG];

	va_start (argptr,fmt);
	Q_vsnprintf (msg, sizeof(msg), fmt, argptr);
	va_end (argptr);

	FS_Write(msg, strlen(msg), h);
}
