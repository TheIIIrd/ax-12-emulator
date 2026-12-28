; piezo_shaft07.asm - Play the original Shaft 07 loop.
; PIC12F675, 4 MHz | AX-12
; How: Interleave lead and bass pulses with generated percussion on GP0.
; JP1=PIEZO, JP2=LED-DATA, JP3=LED-Latch, JP4=S3, JP5=OFF
; Demo: Enable sound at low volume and run at 1x. The 16 bars repeat.

        list    p=12f675
        #include <p12f675.inc>
        __CONFIG _INTRC_OSC_NOCLKOUT & _WDT_OFF & _MCLRE_ON

REST    equ     0
CUT     equ     0x40
MIDG    equ     0x80
LINK    equ     0xC0
KICK    equ     0x40
HAT     equ     0x80
SNARE   equ     0xC0
nG2     equ     .4
nAb2    equ     .5
nA2     equ     .6
nBb2    equ     .7
nC3     equ     .9
nD3     equ     .11
nEb3    equ     .12
nE3     equ     .13
nF3     equ     .14
nG3     equ     .16
nAb3    equ     .17
nA3     equ     .18
nBb3    equ     .19
nC4     equ     .21
nD4     equ     .23
nEb4    equ     .24
nF4     equ     .26
nG4     equ     .28
nAb4    equ     .29
nA4     equ     .30
nBb4    equ     .31
nC5     equ     .33
nD5     equ     .35
nEb5    equ     .36
nF5     equ     .38
nG5     equ     .40
nAb5    equ     .41
nA5     equ     .42
nBb5    equ     .43
nC6     equ     .45
nD6     equ     .47

        cblock  0x20
posn
lead
drums
gate
blockno
samples
seed
maskbit
loA
hiA
loB
hiB
incAL
incAH
incBL
incBH
saveL
saveH
        endc

        org     0
        goto    start
        org     4
        retfie

start
        bsf     STATUS, RP0
        clrf    ANSEL
        movlw   b'00111110'
        movwf   TRISIO
        bcf     STATUS, RP0
        movlw   7
        movwf   CMCON
        clrf    GPIO
; Restart both oscillators and the noise sequence together.
loop0
        clrf    posn
        clrf    loA
        clrf    hiA
        clrf    loB
        clrf    hiB
        movlw   0xA7
        movwf   seed

; Read both tracks at the same position.
slot
        movlw   1
        movwf   PCLATH
        movf    posn, w
        call    lookup
        movwf   lead
        movlw   2
        movwf   PCLATH
        movf    posn, w
        call    lookup
        movwf   drums
        movlw   3
        movwf   PCLATH
        movf    lead, w
        andlw   0x3F
        call    lookup
        movwf   incAL
        movf    lead, w
        andlw   0x3F
        iorlw   0x40
        call    lookup
        movwf   incAH
        movf    drums, w
        andlw   0x3F
        call    lookup
        movwf   saveL
        movf    drums, w
        andlw   0x3F
        iorlw   0x40
        call    lookup
        movwf   saveH
        clrf    PCLATH

; Lead gate in blocks.
        movlw   .15
        btfsc   lead, 6
        movlw   .7
        btfsc   lead, 7
        movlw   .11
        movwf   gate
        movf    lead, w
        andlw   0xC0
        xorlw   LINK
        movlw   .16
        btfsc   STATUS, Z
        movwf   gate
        movf    lead, w
        andlw   0x3F
        btfsc   STATUS, Z
        clrf    hiA

; Start bass or percussion.
        clrf    maskbit
        clrf    blockno
        clrf    hiB
        clrf    loB
        movf    saveL, w
        movwf   incBL
        movf    saveH, w
        movwf   incBH
        btfsc   drums, 7
        goto    hit
        btfss   drums, 6
        goto    play
        movlw   HIGH .540
        movwf   incBH
        movlw   LOW .540
        movwf   incBL
        goto    play
hit
        movlw   0x80
        movwf   maskbit

play
        banksel GPIO
        movlw   .194
        movwf   samples
; Two 16-cycle slots per sample.
osc
        movf    seed, w
        andwf   maskbit, w
        xorwf   hiB, f
        movf    incAL, w
        addwf   loA, f
        movf    incAH, w
        btfsc   STATUS, C
        addlw   1
        addwf   hiA, f
        movlw   0
        btfsc   hiA, 7
        movlw   1
        movwf   GPIO
; Galois noise generator.
        bcf     STATUS, C
        rrf     seed, f
        movlw   0xB8
        btfsc   STATUS, C
        xorwf   seed, f
        nop
        movf    incBL, w
        addwf   loB, f
        movf    incBH, w
        btfsc   STATUS, C
        addlw   1
        addwf   hiB, f
        movlw   0
        btfsc   hiB, 7
        movlw   1
        movwf   GPIO
        decfsz  samples, f
        goto    osc

        incf    blockno, f
        movf    blockno, w
        xorwf   gate, w
        btfss   STATUS, Z
        goto    rhythm
        clrf    incAL
        clrf    incAH
        clrf    hiA
rhythm
        movf    blockno, w
        xorlw   .12
        btfsc   STATUS, Z
        goto    muteB
        btfsc   blockno, 4
        goto    advance
        btfsc   drums, 7
        goto    noise
        btfss   drums, 6
        goto    play
; Pitch drop on the kick.
        movf    blockno, w
        xorlw   1
        btfsc   STATUS, Z
        goto    drop1
        movf    blockno, w
        xorlw   2
        btfsc   STATUS, Z
        goto    drop2
        movf    blockno, w
        xorlw   3
        btfsc   STATUS, Z
        goto    drop3
        movf    blockno, w
        xorlw   4
        goto    restore
drop1
        movlw   1
        movwf   incBH
        movlw   .60
        movwf   incBL
        goto    play
drop2
        clrf    incBH
        movlw   .207
        movwf   incBL
        goto    play
drop3
        movlw   .147
        movwf   incBL
        goto    play
noise
        movlw   2
        btfsc   drums, 6
        movlw   6
        xorwf   blockno, w
restore
        btfss   STATUS, Z
        goto    play
        clrf    maskbit
        clrf    hiB
        clrf    loB
        movf    saveL, w
        movwf   incBL
        movf    saveH, w
        movwf   incBH
        goto    play
muteB
        clrf    incBL
        clrf    incBH
        clrf    hiB
        goto    play
; The 8-bit position wraps after the last slot.
advance
        incfsz  posn, f
        goto    slot
        goto    loop0
; PCLATH selects the table page. W selects the entry.
lookup
        movwf   PCL

        org     0x100
; Lead
; Bar 01
        dt      REST, REST, REST, REST
        dt      nA4+CUT, REST, nD5+CUT, nEb5+CUT
        dt      nD5+MIDG, REST, nA4+CUT, REST
        dt      nF4+CUT, nG4+CUT, nEb4+CUT, REST
; Bar 02
        dt      REST, nD4+CUT, REST, nF4+CUT
        dt      nAb4+MIDG, REST, nG4+CUT, nF4+CUT
        dt      nEb4+LINK, nEb4, nA3+CUT, REST
        dt      nC4+CUT, nEb4+CUT, nF4+CUT, nEb4+CUT
; Bar 03
        dt      nD4+MIDG, REST, nD5+CUT, REST
        dt      nA4+CUT, nC5+CUT, nD5+LINK, nD5
        dt      nF5+MIDG, REST, nEb5+CUT, nD5+CUT
        dt      nA4+MIDG, REST, nF4+CUT, nG4+CUT
; Bar 04
        dt      nAb4+LINK, nAb4, nC5+CUT, nAb4+CUT
        dt      nG4+MIDG, REST, nF4+CUT, nEb4+CUT
        dt      nD4+CUT, REST, nEb4+CUT, REST
        dt      nA4+CUT, nAb4+CUT, nF4+CUT, nEb4+CUT
; Bar 05
        dt      nD5+LINK, nD5, nA4+CUT, nD5+CUT
        dt      nF5+LINK, nF5, nEb5+CUT, nD5+CUT
        dt      nC5+CUT, nA4+CUT, REST, nC5+CUT
        dt      nD5+MIDG, REST, nA4+CUT, REST
; Bar 06
        dt      nBb4+CUT, nD5+CUT, nF5+CUT, nBb5+CUT
        dt      nA5+LINK, nA5, nF5+CUT, nD5+CUT
        dt      nEb5+LINK, nEb5, nG5+CUT, nF5+CUT
        dt      nEb5+CUT, nC5+CUT, nA4+CUT, nC5+CUT
; Bar 07
        dt      nD5+LINK, nD5, nA4+CUT, nD5+CUT
        dt      nF5+LINK, nF5, nG5+CUT, nAb5+CUT
        dt      nA5+MIDG, REST, nG5+CUT, nF5+CUT
        dt      nD5+MIDG, REST, nF5+CUT, nG5+CUT
; Bar 08
        dt      nAb5+LINK, nAb5, nG5+CUT, nF5+CUT
        dt      nEb5+LINK, nEb5, nC5+CUT, nA4+CUT
        dt      nD5+LINK, nD5, nD4+CUT, REST
        dt      REST, REST, REST, REST
; Bar 09
        dt      REST, REST, nF4+CUT, nA4+CUT
        dt      nC5+LINK, nC5, nA4+CUT, nF4+CUT
        dt      nBb4+MIDG, REST, nD5+CUT, REST
        dt      nF5+MIDG, REST, nD5+CUT, nC5+CUT
; Bar 10
        dt      REST, REST, nEb4+CUT, nG4+CUT
        dt      nBb4+LINK, nBb4, nG4+CUT, nEb4+CUT
        dt      nA4+MIDG, REST, nC5+CUT, REST
        dt      nEb5+MIDG, REST, nC5+CUT, nA4+CUT
; Bar 11
        dt      nG4+CUT, nBb4+CUT, nD5+CUT, nG5+CUT
        dt      nF5+CUT, nD5+CUT, nBb4+CUT, nG4+CUT
        dt      nAb4+CUT, nC5+CUT, nEb5+CUT, nAb5+CUT
        dt      nG5+CUT, nEb5+CUT, nC5+CUT, nAb4+CUT
; Bar 12
        dt      nA4+CUT, REST, nA5+CUT, REST
        dt      nEb5+CUT, REST, nC5+CUT, REST
        dt      nA4+CUT, nBb4+CUT, nC5+CUT, nEb5+CUT
        dt      nF5+CUT, nEb5+CUT, nC5+CUT, nA4+CUT
; Bar 13
        dt      nD5+LINK, nD5, nA4+CUT, nD5+CUT
        dt      nF5+LINK, nF5, nEb5+CUT, nD5+CUT
        dt      nC5+CUT, nA4+CUT, REST, nC5+CUT
        dt      nD5+MIDG, REST, nF5+CUT, nG5+CUT
; Bar 14
        dt      nAb5+MIDG, REST, nG5+CUT, nF5+CUT
        dt      nEb5+LINK, nEb5, nC5+CUT, nEb5+CUT
        dt      nD5+CUT, nF5+CUT, nA5+CUT, nD6+CUT
        dt      nC6+CUT, nA5+CUT, nF5+CUT, nEb5+CUT
; Bar 15
        dt      nD5+CUT, nD4+CUT, REST, nD5+CUT
        dt      nF5+CUT, nD4+CUT, REST, nG5+CUT
        dt      nAb5+CUT, nG5+CUT, nF5+CUT, nEb5+CUT
        dt      nC5+CUT, nEb5+CUT, nA4+CUT, nC5+CUT
; Bar 16
        dt      nD5+LINK, nD5+LINK, nD5, nD4+CUT
        dt      REST, nA4+CUT, nD5+CUT, REST
        dt      nD4+CUT, REST, nEb4+CUT, REST
        dt      nD4+MIDG, REST, REST, REST

        org     0x200
; Bass and drums
; Bar 01
        dt      nD3+KICK, nD3, REST, nD3
        dt      nD3+SNARE, REST, nF3+KICK, nD3
        dt      nD3+KICK, REST, nD3, nG3+HAT
        dt      nEb3+SNARE, nD3, REST, nC3
; Bar 02
        dt      nD3+KICK, REST, nD3, nD3+HAT
        dt      nF3+SNARE, nD3, nAb3+KICK, REST
        dt      nG3+KICK, nD3, REST, nD3
        dt      nEb3+SNARE, REST, nC3, nEb3
; Bar 03
        dt      nD3+KICK, nD3, REST, nD3
        dt      nD3+SNARE, REST, nF3+KICK, nD3
        dt      nD3+KICK, REST, nD3, nG3+HAT
        dt      nEb3+SNARE, nD3, REST, nC3
; Bar 04
        dt      nAb2+KICK, REST, nAb3, nAb2
        dt      nG2+SNARE, nG3, nF3+KICK, nG2
        dt      nEb3+KICK, REST, nEb3, nD3+HAT
        dt      nA2+SNARE, nA3, nC3, nEb3
; Bar 05
        dt      nD3+KICK, REST, nD3, nA3+HAT
        dt      nD3+SNARE, nD3, nF3+KICK, REST
        dt      nC3+KICK, nC3, REST, nG3+HAT
        dt      nC3+SNARE, nC3, nA2, nC3
; Bar 06
        dt      nBb2+KICK, nBb2, REST, nF3+HAT
        dt      nBb2+SNARE, REST, nBb2+KICK, nD3
        dt      nEb3+KICK, REST, nEb3, nBb3+HAT
        dt      nC3+SNARE, nC3, REST, nA2
; Bar 07
        dt      nD3+KICK, nD3, REST, nA3+HAT
        dt      nD3+SNARE, nF3, nD3+KICK, REST
        dt      nG2+KICK, nG3, REST, nD3+HAT
        dt      nG2+SNARE, nD3, nF3, nG3
; Bar 08
        dt      nAb2+KICK, nAb2, REST, nAb3
        dt      nEb3+SNARE, nEb3, nC3+KICK, REST
        dt      nD3+KICK, nD3, nD3+SNARE, REST
        dt      nD3+KICK, REST, REST+SNARE, REST+SNARE
; Bar 09
        dt      nBb2+KICK, REST, nF3, REST
        dt      nBb3+HAT, REST, nF3, REST
        dt      nBb2+SNARE, REST, nF3, REST
        dt      nBb2+KICK, REST, nC3+HAT, REST
; Bar 10
        dt      nEb3+KICK, REST, nBb3, REST
        dt      nEb4+HAT, REST, nBb3, REST
        dt      nA2+SNARE, REST, nE3, REST
        dt      nA2+KICK, REST, nC3+HAT, REST
; Bar 11
        dt      nG2+KICK, REST, nG3, REST
        dt      nG2+SNARE, REST, nG3+KICK, nG2
        dt      nAb2+KICK, REST, nAb3, REST
        dt      nAb2+SNARE, nAb2, nEb3+KICK, REST
; Bar 12
        dt      nA2+KICK, nA2, nA3+HAT, nA2
        dt      nA2+SNARE, nA2, nA3+KICK, nA2
        dt      nA2+KICK, REST, nA2+SNARE, nA2
        dt      REST+SNARE, REST+SNARE, nC3+KICK, nEb3+KICK
; Bar 13
        dt      nD3+KICK, nD3, REST, nA3+HAT
        dt      nD3+SNARE, nD3, nF3+KICK, REST
        dt      nC3+KICK, nC3, REST, nG3+HAT
        dt      nC3+SNARE, nC3, nA2, nC3
; Bar 14
        dt      nAb2+KICK, REST, nAb2, nEb3+HAT
        dt      nEb3+SNARE, REST, nC3+KICK, nEb3
        dt      nD3+KICK, nD3, REST, nA3+HAT
        dt      nD3+SNARE, nD3, nF3, nEb3
; Bar 15
        dt      nD3+KICK, nD3, REST, nD3
        dt      nD3+SNARE, nD3, REST, nD3
        dt      nAb2+KICK, nAb2, nG2+KICK, nG2
        dt      nF3+SNARE, nEb3, nC3+KICK, nEb3
; Bar 16
        dt      nD3+KICK, REST, nD3, nD3+HAT
        dt      REST+SNARE, nA2+KICK, nD3, REST
        dt      nD3+KICK, REST, nEb3+KICK, REST
        dt      nD3+KICK, REST, REST, REST

        org     0x300
; Phase step, low byte
        dt      0x00, 0xAE, 0xB8, 0xC3, 0xCF, 0xDB, 0xE8, 0xF6
        dt      0x05, 0x14, 0x25, 0x36, 0x48, 0x5C, 0x71, 0x87
        dt      0x9E, 0xB6, 0xD1, 0xEC, 0x09, 0x28, 0x49, 0x6C
        dt      0x91, 0xB8, 0xE1, 0x0D, 0x3C, 0x6D, 0xA1, 0xD8
        dt      0x13, 0x51, 0x93, 0xD8, 0x22, 0x70, 0xC3, 0x1B
        dt      0x77, 0xDA, 0x42, 0xB1, 0x26, 0xA2, 0x25, 0xB0
        dt      0x44, 0xE0, 0x86, 0x35, 0xEF, 0xB4, 0x84, 0x61
        dt      0x4B, 0x44, 0x4A, 0x61, 0x88

        org     0x340
; Phase step, high byte
        dt      0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
        dt      0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01
        dt      0x01, 0x01, 0x01, 0x01, 0x02, 0x02, 0x02, 0x02
        dt      0x02, 0x02, 0x02, 0x03, 0x03, 0x03, 0x03, 0x03
        dt      0x04, 0x04, 0x04, 0x04, 0x05, 0x05, 0x05, 0x06
        dt      0x06, 0x06, 0x07, 0x07, 0x08, 0x08, 0x09, 0x09
        dt      0x0A, 0x0A, 0x0B, 0x0C, 0x0C, 0x0D, 0x0E, 0x0F
        dt      0x10, 0x11, 0x12, 0x13, 0x14

        end
