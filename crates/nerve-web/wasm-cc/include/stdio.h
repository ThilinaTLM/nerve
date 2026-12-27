#pragma once
#include <stddef.h>
typedef struct FILE FILE;
#define stderr ((FILE *)1)
int fprintf(FILE *stream, const char *format, ...);
int snprintf(char *buffer, size_t size, const char *format, ...);
