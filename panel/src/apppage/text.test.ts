import assert from 'node:assert/strict';
import { test } from 'node:test';

import { inOneLine, saidPhrases, splitText } from './text.ts';

test('the first sentence is the line under the name, the rest is the text', () => {
    assert.deepEqual(splitText('Музыка с YouTube на вашей колонке. Скажите, что включить.'), {
        line: 'Музыка с YouTube на вашей колонке',
        text: 'Скажите, что включить.',
    });
    assert.deepEqual(splitText('Погода на сегодня'), { line: 'Погода на сегодня', text: null });
    assert.deepEqual(splitText('Хочешь сказку? Скажите какую.'), { line: 'Хочешь сказку?', text: 'Скажите какую.' });
});

test('a dot inside a number or a short word does not end the sentence', () => {
    assert.equal(splitText('Работает с версией 2.0 и новее. Дальше').line, 'Работает с версией 2.0 и новее');
    assert.equal(splitText('Мосты, кружки и т. д. для печати. Дальше').line, 'Мосты, кружки и т. д. для печати');
});

test('a sentence ends the way its language ends it', () => {
    assert.deepEqual(splitText('آپ کے شہر کا موسم۔ پوچھیں کہ کیا بارش ہوگی؟'), { line: 'آپ کے شہر کا موسم', text: 'پوچھیں کہ کیا بارش ہوگی؟' });
    assert.deepEqual(splitText('कहानी सुननी है? कहें कौन सी। फिर सुनें।'), { line: 'कहानी सुननी है?', text: 'कहें कौन सी। फिर सुनें।' });
});

test('sentences stand in one line, a stop between them', () => {
    assert.equal(inOneLine(['Своё слово', null, 'Поставится вместе'], 'ru'), 'Своё слово. Поставится вместе');
    assert.equal(inOneLine(['Не вышло.', 'Нет сети'], 'ru'), 'Не вышло. Нет сети');
    assert.equal(inOneLine(['इंस्टॉल होगा', 'माँगता है: आवाज़'], 'hi'), 'इंस्टॉल होगा। माँगता है: आवाज़');
    assert.equal(inOneLine(['ایک', 'دو'], 'ur'), 'ایک۔ دو');
    assert.equal(inOneLine(['', undefined, false], 'en'), '');
});

test('a long first sentence stays in the text whole', () => {
    const long = `${'Очень длинное предложение о том, что умеет приложение, '.repeat(4)}и всё. Второе.`;
    assert.deepEqual(splitText(long), { line: null, text: long });
    assert.deepEqual(splitText('  '), { line: null, text: null });
    assert.deepEqual(splitText(null), { line: null, text: null });
});

test('phrases are as people say them, each once', () => {
    assert.deepEqual(saidPhrases(['какая погода {when}', 'какая погода {where}', 'дождь будет?', ' ']), ['какая погода …', 'дождь будет?']);
});
