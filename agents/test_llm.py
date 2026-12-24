"""Tests with a fake network and a fake clock. No keys, no real calls."""

import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from agents import llm as m

GEMINI_OK = {
    "status": "completed",
    "usage": {"total_tokens": 30},
    "steps": [
        {"type": "thought"},
        {"type": "model_output", "content": [{"type": "text", "text": "ready"}]},
    ],
}


def groq_ok(content="ready", finish="stop", tokens=50):
    return {"choices": [{"message": {"content": content}, "finish_reason": finish}], "usage": {"total_tokens": tokens}}


class Fake:
    def __init__(self, *replies):
        self.replies, self.sent, self.waits, self.now = list(replies), [], [], 0.0

    def post(self, url, headers, body):
        self.sent.append((url, headers, body))
        reply = self.replies.pop(0)
        if callable(reply):
            reply = reply(body)
        if isinstance(reply, Exception):
            raise reply
        return reply if isinstance(reply, tuple) else (200, {}, reply)

    def sleep(self, seconds):
        self.waits.append(seconds)
        self.now += seconds

    def llm(self):
        return m.LLM(post=self.post, sleep=self.sleep, clock=lambda: self.now)


class HelperTest(unittest.TestCase):
    def setUp(self):
        patches = [
            mock.patch.object(m, "load_env", lambda: None),
            mock.patch.dict(os.environ, {"GEMINI_API_KEY": "test-g", "GROQ_API_KEY": "test-q"}, clear=True),
        ]
        for patch in patches:
            patch.start()
            self.addCleanup(patch.stop)

    def test_both_models_answer(self):
        fake = Fake(GEMINI_OK, groq_ok())
        llm = fake.llm()
        self.assertEqual(llm.plan("hi", system="be short"), "ready")
        self.assertEqual(llm.check("hi"), "ready")
        self.assertIs(fake.sent[0][2]["store"], False)
        self.assertEqual(fake.sent[0][2]["system_instruction"], "be short")
        self.assertEqual(llm.used["groq"], {"requests": 1, "tokens": 50})

    def test_missing_key_sends_nothing(self):
        del os.environ["GROQ_API_KEY"]
        fake = Fake()
        with self.assertRaisesRegex(m.LLMError, "GROQ_API_KEY is not set"):
            fake.llm().check("hi")
        self.assertEqual(fake.sent, [])

    def test_waits_as_told_then_retries(self):
        fake = Fake((429, {"Retry-After": "7"}, {"error": {"message": "slow down"}}), groq_ok())
        self.assertEqual(fake.llm().check("hi"), "ready")
        self.assertEqual(fake.waits, [7.0])

    def test_backs_off_on_network_error_and_503(self):
        fake = Fake(OSError("offline"), (503, {}, {}), GEMINI_OK)
        self.assertEqual(fake.llm().plan("hi"), "ready")
        self.assertEqual(len(fake.waits), 2)
        self.assertLess(fake.waits[0], fake.waits[1])

    def test_daily_quota_and_long_waits_are_not_retried(self):
        for reply in ((429, {}, {"error": {"code": "quota_exceeded"}}), (429, {"retry-after": "3600"}, {})):
            fake = Fake(reply)
            with self.assertRaises(m.LimitReached):
                fake.llm().plan("hi")
            self.assertEqual(len(fake.sent), 1)

    def test_bad_key_is_not_retried(self):
        fake = Fake((401, {}, {"error": {"message": "bad key"}}))
        with self.assertRaisesRegex(m.LLMError, "401"):
            fake.llm().check("hi")
        self.assertEqual(len(fake.sent), 1)

    def test_cut_off_answer_is_an_error(self):
        with self.assertRaisesRegex(m.LLMError, "cut the answer off"):
            Fake(groq_ok(finish="length")).llm().check("hi")

    def test_stays_under_requests_per_minute(self):
        fake = Fake(*[groq_ok(tokens=10)] * 11)
        llm = fake.llm()
        for _ in range(11):
            llm.check("hi", max_output=100)
        self.assertEqual(fake.waits, [60.0])

    def test_stays_under_tokens_per_minute(self):
        fake = Fake(groq_ok(tokens=7_000), groq_ok())
        llm = fake.llm()
        llm.check("hi")
        llm.check("hi")
        self.assertEqual(fake.waits, [60.0])

    def test_grouped_checks_keep_order_and_never_guess(self):
        def answer(body):
            sent = json.loads(body["messages"][0]["content"].split("ITEMS:\n")[1])
            rows = [{"n": x["n"], "answer": x["item"]["id"]} for x in sent if x["item"]["id"] != 3]
            return (200, {}, groq_ok(json.dumps({"answers": rows[::-1]})))

        fake = Fake(answer, answer, answer)
        answers = fake.llm().check_many("Echo the id.", [{"id": i} for i in range(25)])
        self.assertEqual(len(fake.sent), 3)
        self.assertEqual(answers, [None if i == 3 else i for i in range(25)])

    def test_long_items_are_split_by_size(self):
        items = [{"quote": "x" * 6_000}] * 4
        self.assertEqual(list(m.group_items(items)), [[0], [1], [2], [3]])


class EnvTest(unittest.TestCase):
    def test_reads_file_but_environment_wins(self):
        with tempfile.TemporaryDirectory() as folder, mock.patch.dict(os.environ, {"B": "real"}, clear=True):
            path = Path(folder) / ".env"
            path.write_text('# note\nA="from-file"\nB=from-file\nC=\n', encoding="utf-8")
            m.load_env(path)
            self.assertEqual(dict(os.environ), {"A": "from-file", "B": "real"})


if __name__ == "__main__":
    unittest.main()
