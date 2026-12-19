"""Measured stutter rule on phonemes from the five labelled takes."""
import pytest

from scriptcast.tools.stutter_check import find_stutters


@pytest.mark.parametrize(
    "take_id, expected, heard, flagged",
    [
        (
            "9f7bbbbcbfcc2da8",
            "t w ɛ n t i w ə n t uː t w ɛ n t i t w ɛ n t i f aɪ v k ɪ l ɹ z ə v p l i s ɔ f ɪ s ɹ z ju z d eɪ t i t uː h æ n d",
            "t w n t i w ə n t ə t w ɛ n i t w ɛ n i f aɪ v k ɪ l ɹ z ə v p ə l i ɔ f ɪ s ɔ f ɪ s ɹ z j uː z d eɪ t i t uː h æ n ɡ ə n z θ ɹ t i f",
            True,
        ),
        (
            "fee98b04591cdb95",
            "s t i n s t æ n d ɹ d f aɪɚ ɹ ɑːɹ m z h ɪ s t ɹ ɹ i z t ɹ eɪ s ð ə n eɪ m t uː ɑːɹ m l aɪ t eɪ f ɛɹ tʃ aɪ l d d ɪ v ɪ ʒ ə n",
            "s s ɪ k s t i n s t æ n d ɹ d f aɪ ɹ ɑːɹ m z h ɪ s t ɹ ɹ i z t ɹ eɪ s t ɹ eɪ s ð ə n eɪ m t ə ɑːɹ m ə l aɪ t ə f ɛɹ tʃ aɪ l d d ɪ ɪ v ɪ ʒ ə n",
            True,
        ),
        (
            "2cd313964ba36aa2",
            "ɪ ŋ ɹ aɪ t ɔ n t ɔ p ə v eɪ k ɹ ɪ t ɪ k l b ə ɡ ɪ n h ɛ l ɹ h ɛ l ɹ k ɔ l d k ɔ m ə n ju s w ɪ ð aʊ t d ɪ f aɪ n ɪ ŋ ɪ ts ju n",
            "ɪ t ɪ ŋ ɹ aɪ t ɔ n t ɔ p ə v ə k ɹ ɪ t ɪ k l b ə ɡ æ n d h ɛ l ɹ h ɛ l ɹ k ɔ l d k ɔ m ə n j uː s w ɪ ð aʊ t d ɪ f aɪ n ɪ ŋ t s j uː n",
            False,
        ),
        (
            "819db38904c3c52b",
            "s ɛ t h aʊ æ n d w aɪ æ n d æ s k t f ɔːɹ eɪ ɹ ɛ p ɹ ɪ z ɛ n t ə t ɪ v æ n l ɔ ɡ n ɛ v ɹ eɪ t w ɪ n ɹ æ h ɪ m i",
            "s ɛ t h aʊ æ n d w aɪ æ n d æ s t f ɔːɹ ɹ ə ɹ ɛ p ɹ ɪ z ɛ n t ɪ t ɪ v æ n ə l ɔ ɡ n ɛ v ɹ ɹ ə t w ɪ n ɹ ə h i m i",
            False,
        ),
        (
            "d18cf21233efafc5",
            "l ɛ t m i k l oʊ s d ɪ ɹ ɛ k t l i t uː ð ə n aɪ n ə v ju ju m eɪ n t eɪ n ð ɪ s k oʊ d ð i z t ɛ n b ə ɡ z",
            "l ɛ t m i k l oʊ z d ɪ ɹ ɛ k l i t ə ð ə n aɪ n ə v j uː j uː m eɪ n t eɪ n ð ɪ s k oʊ d ð i z t ɛ n b ə ɡ z",
            False,
        ),
    ],
)
def test_labelled_take_phonemes(take_id, expected, heard, flagged):
    hits = find_stutters(expected.split(), heard.split())
    assert bool(hits) is flagged, take_id


def test_two_phoneme_repeat_is_never_flagged():
    assert find_stutters("ɹ ɛ p ɹ ɪ z ɛ n t ə t ɪ v".split(),
                         "ɹ ɛ p ɹ ɪ z ɛ n t ɪ t ɪ v".split()) == []
