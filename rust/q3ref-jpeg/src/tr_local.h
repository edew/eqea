/* Stands in for code/renderer/tr_local.h when the oracle builds jerror.c and
   jmemnobs.c: all they take from it is `ri` (the refimport_t from
   tr_public.h, as tr_local.h declares it), ERR_FATAL and PRINT_ALL from
   q_shared.h. Pulling in the real tr_local.h would need the GL headers.

   Part of the GPL Quake III Arena source port, GPLv2 or later. */
#ifndef TR_LOCAL_H
#define TR_LOCAL_H

#include "../game/q_shared.h"
#include "tr_public.h"

extern refimport_t ri;

#endif
