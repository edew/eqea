/* cl_net_chan.c as the oracle builds it (renamed by rename.h), with accessors for
   its static state that the comparison tests read and set. */
#include "cl_net_chan.c"

/* the static encoder and decoder */
void ref_CL_Netchan_Encode_acc( msg_t *msg ) {
	CL_Netchan_Encode( msg );
}
void ref_CL_Netchan_Decode_acc( msg_t *msg ) {
	CL_Netchan_Decode( msg );
}
