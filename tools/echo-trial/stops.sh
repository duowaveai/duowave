#!/bin/sh
# The sound for `echo-trial stops`: an answer full of stop words, and short stops of a person. Synthesized into files by
# the Mac's own `say` (nothing is played), the rooms taken from what prepare.sh made.
#
# ./stops.sh <sound of prepare.sh> <new folder>
set -eu
[ $# -eq 2 ] || { sed -n '2,6p' "$0"; exit 2; }
from=$(cd "$1" && pwd)
mkdir -p "$2/ours" "$2/people"
cd "$2"
ln -sfn "$from/rooms" rooms

make() {
    say -v "$2" -o made.aiff "$3"
    afconvert -f WAVE -d LEI16@16000 -c 1 made.aiff "$1"
    rm made.aiff
}

make ours/1.wav Milena "Молока хватит на два дня. Хватит ли муки, я не знаю. Стоп. Так называется первая остановка."
make ours/2.wav Milena "Подождите минуту, пока закипит вода. Потом хватит пяти минут. Стой у плиты. Хватит, если вода уходит."
make ours/3.wav Milena "Сигнал стоп горит красным. Хватит. Это слово он сказал дважды. Подожди. Это третье слово в списке."
make ours/4.wav Milena "Не надо спешить. Отмена заказа бесплатна. Стоп кран находится слева. Тихо. Так звали их собаку."

n=0
for name in Eddy Flo Grandma Grandpa Reed Rocko Sandy Shelley; do
    for word in "¡Para!" "Basta."; do
        n=$((n + 1))
        make "people/es-$n.wav" "$name (Spanish (Spain))" "$word"
    done
done
for word in "Стоп." "Хватит." "Подожди." "Стой."; do
    n=$((n + 1))
    make "people/ru-$n.wav" Milena "$word"
done
for name in Samantha Daniel Karen; do
    n=$((n + 1))
    make "people/en-$n.wav" "$name" "Stop."
done
echo "$n stops in $2"
