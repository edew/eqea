/* The C types the SDL layer and linux_qgl.c share with the renderer, the
   client and the sound code; build.rs runs bindgen on this (USE_SDL). */
#include "renderer/tr_local.h"
#include "client/client.h"
#include "client/snd_local.h"
