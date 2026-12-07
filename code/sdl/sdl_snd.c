/*
===========================================================================
Copyright (C) 1999-2005 Id Software, Inc.

This file is part of Quake III Arena source code.

Quake III Arena source code is free software; you can redistribute it
and/or modify it under the terms of the GNU General Public License as
published by the Free Software Foundation; either version 2 of the License,
or (at your option) any later version.

Quake III Arena source code is distributed in the hope that it will be
useful, but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU General Public License for more details.

You should have received a copy of the GNU General Public License
along with Foobar; if not, write to the Free Software
Foundation, Inc., 51 Franklin St, Fifth Floor, Boston, MA  02110-1301  USA
===========================================================================
*/
/*
** sdl_snd.c: sound output through an SDL3 audio stream.
**
** Replaces linux_snd.c (OSS, which mapped the card's DMA buffer). The mixer
** paints into dma.buffer as a ring; SDL asks for data from its own thread,
** and we hand over the ring from the play position onwards. The play
** position is what SNDDMA_GetDMAPos reports, as the DMA pointer was.
*/

#include <SDL3/SDL.h>

#include "../game/q_shared.h"
#include "../client/snd_local.h"

static cvar_t *sndbits;
static cvar_t *sndspeed;
static cvar_t *sndchannels;
static cvar_t *sndsamples;

static SDL_AudioStream *stream;
static int dmapos;		// play position in the ring, in mono samples
static int dmasize;		// ring size in bytes

void Snd_Memset( void *dest, const int val, const size_t count ) {
	Com_Memset( dest, val, count );
}

/*
** SNDDMA_Callback: SDL wants at least additional bytes more; give it them
** from the ring, wrapping at the end.
*/
static void SDLCALL SNDDMA_Callback( void *userdata, SDL_AudioStream *s, int additional, int total ) {
	int bytesPerSample = dma.samplebits / 8;
	int pos;

	// whole sample frames, as SDL asks
	additional -= additional % ( bytesPerSample * dma.channels );
	pos = dmapos * bytesPerSample;
	while ( additional > 0 ) {
		int n = dmasize - pos;

		if ( n > additional ) {
			n = additional;
		}
		SDL_PutAudioStreamData( s, dma.buffer + pos, n );
		additional -= n;
		pos += n;
		if ( pos >= dmasize ) {
			pos = 0;
		}
	}
	dmapos = pos / bytesPerSample;
}

qboolean SNDDMA_Init( void ) {
	SDL_AudioSpec spec;
	int samples;

	sndbits = Cvar_Get( "sndbits", "16", CVAR_ARCHIVE );
	sndspeed = Cvar_Get( "sndspeed", "0", CVAR_ARCHIVE );
	sndchannels = Cvar_Get( "sndchannels", "2", CVAR_ARCHIVE );
	sndsamples = Cvar_Get( "sndsamples", "0", CVAR_ARCHIVE );

	if ( !SDL_WasInit( SDL_INIT_AUDIO ) && !SDL_InitSubSystem( SDL_INIT_AUDIO ) ) {
		Com_Printf( "SDL_Init(SDL_INIT_AUDIO) failed: %s\n", SDL_GetError() );
		return qfalse;
	}

	SDL_zero( spec );
	spec.format = sndbits->integer == 8 ? SDL_AUDIO_U8 : SDL_AUDIO_S16;
	// 22050 Hz, as linux_snd.c tried first
	spec.freq = sndspeed->integer ? sndspeed->integer : 22050;
	spec.channels = sndchannels->integer == 1 ? 1 : 2;

	stream = SDL_OpenAudioDeviceStream( SDL_AUDIO_DEVICE_DEFAULT_PLAYBACK, &spec, SNDDMA_Callback, NULL );
	if ( !stream ) {
		Com_Printf( "Couldn't open an audio device: %s\n", SDL_GetError() );
		SDL_QuitSubSystem( SDL_INIT_AUDIO );
		return qfalse;
	}

	dma.samplebits = SDL_AUDIO_BITSIZE( spec.format );
	dma.speed = spec.freq;
	dma.channels = spec.channels;
	// The mixer masks ring positions, so the size is a power of two: about
	// half a second, or sndsamples.
	samples = sndsamples->integer;
	if ( samples <= 0 ) {
		samples = 1;
		while ( samples < dma.speed * dma.channels / 2 ) {
			samples <<= 1;
		}
	}
	dma.samples = samples;
	dma.submission_chunk = 1;
	dmasize = dma.samples * dma.samplebits / 8;
	dma.buffer = calloc( 1, dmasize );
	if ( dma.samplebits == 8 ) {
		memset( dma.buffer, 0x80, dmasize );
	}
	dmapos = 0;

	Com_Printf( "SDL audio driver %s, device \"%s\": %d Hz, %d bits, %d channels, %d samples\n",
		SDL_GetCurrentAudioDriver(),
		SDL_GetAudioDeviceName( SDL_GetAudioStreamDevice( stream ) ),
		dma.speed, dma.samplebits, dma.channels, dma.samples );

	SDL_ResumeAudioStreamDevice( stream );
	return qtrue;
}

int SNDDMA_GetDMAPos( void ) {
	int pos;

	SDL_LockAudioStream( stream );
	pos = dmapos;
	SDL_UnlockAudioStream( stream );
	return pos;
}

void SNDDMA_Shutdown( void ) {
	if ( stream ) {
		SDL_DestroyAudioStream( stream );
		stream = NULL;
	}
	if ( SDL_WasInit( SDL_INIT_AUDIO ) ) {
		SDL_QuitSubSystem( SDL_INIT_AUDIO );
	}
	free( dma.buffer );
	dma.buffer = NULL;
	dmapos = dmasize = 0;
}

/*
** SNDDMA_BeginPainting / SNDDMA_Submit bracket the mixer writing the ring;
** hold the stream lock so the callback doesn't read a half-painted chunk.
*/
void SNDDMA_BeginPainting( void ) {
	SDL_LockAudioStream( stream );
}

void SNDDMA_Submit( void ) {
	SDL_UnlockAudioStream( stream );
}
