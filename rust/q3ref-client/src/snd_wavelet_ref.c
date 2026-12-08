/* snd_wavelet.c as the oracle builds it (renamed by rename.h), with accessors for
   its static state that the comparison tests read and set. */
#include "snd_wavelet.c"

qboolean *ref_snd_madeTable( void ) {
	return &madeTable;
}
