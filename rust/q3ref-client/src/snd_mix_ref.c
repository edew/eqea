/* snd_mix.c as the oracle builds it (renamed by rename.h), with accessors for
   its static state that the comparison tests read and set. */
#include "snd_mix.c"

portable_samplepair_t *ref_snd_paintbuffer( void ) {
	return paintbuffer;
}
int *ref_snd_vol( void ) {
	return &snd_vol;
}
