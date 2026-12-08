/* cl_scrn.c as the oracle builds it (renamed by rename.h), with accessors for
   its static state that the comparison tests read and set. */
#include "cl_scrn.c"

/* the debug graph's static state (SCR_DebugGraph / SCR_DrawDebugGraph) */
int *ref_scr_graph_current( void ) {
	return &current;
}

graphsamp_t *ref_scr_graph_values( void ) {
	return values;
}
