# PC simulator of the task screens, see ez_sim.c
all: out/done

build/Font10x14.c: ../Font10x14.c
	mkdir -p build out
	(echo '#define _BMP16(d) (((d)>>8)&0xFF), ((d)&0xFF)'; sed 's/#include "nanovna.h"/#define wFONT_GET_WIDTH/' $<) > $@

ez_sim: ez_sim.c ../ez_ui.c ../Font7x13b.c build/Font10x14.c
	$(CC) -O1 -g -Wall -Wextra -Wno-macro-redefined -fsanitize=address,undefined -o $@ ez_sim.c ../Font7x13b.c build/Font10x14.c -lm

out/done: ez_sim
	rm -f out/*
	./ez_sim
	if command -v sips >/dev/null; then for f in out/*.bmp; do sips -s format png $$f --out $${f%.bmp}.png >/dev/null && rm $$f; done; fi
	touch $@

clean:
	rm -rf ez_sim ez_sim.dSYM build out
