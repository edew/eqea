/* What the reference files need from the rest of the engine. */
#include <string.h>
#include "q_shared.h"
#include "qcommon.h"

void Com_Memset( void *dest, const int val, const size_t count ) {
	memset( dest, val, count );
}

void Com_Memcpy( void *dest, const void *src, const size_t count ) {
	memcpy( dest, src, count );
}
