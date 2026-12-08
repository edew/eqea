/* cl_cgame.c as the oracle builds it (renamed by rename.h), with accessors for
   its static state that the comparison tests read and set. */
#include "cl_cgame.c"

/* CL_GetServerCommand's bigConfigString is a function static: no accessor
   can reach it. The tests see it through what bcs2 hands to "cs". */

/* the static FloatAsInt, for the tests */
int ref_cl_cgame_FloatAsInt( float f ) {
	return FloatAsInt( f );
}
