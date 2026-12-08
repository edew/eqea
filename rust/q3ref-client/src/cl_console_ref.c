/* cl_console.c as the oracle builds it (renamed by rename.h), with accessors for
   its static state that the comparison tests read and set. */
#include "cl_console.c"

/* con is global (ref_con); cl_console.c has no statics. The console
   width the tests compare against: */
int ref_con_textsize( void ) {
	return CON_TEXTSIZE;
}
