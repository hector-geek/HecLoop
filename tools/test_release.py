"""Release notes must remain bilingual and usable verbatim on GitHub."""
from pathlib import Path
import tempfile
import unittest
import hashlib
import update_sign

from release_preflight import check_notes, render_notes


class Notes(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.file = Path(self.temp.name) / "3.1.0.md"
        self.groups = [(["Open Help."], ["Откройте справку."]), ([], []), ([], []),
                       ([], []), (["Check the checksum."], ["Сверьте хеш."])]
        self.body = render_notes(self.groups)

    def validate(self, body, tag="v3.1.0"):
        self.file.write_text(body, encoding="utf-8")
        check_notes(self.file, "3.1.0", tag)

    def test_current_and_historical_notes(self):
        root = Path(__file__).resolve().parents[1]
        for notes in (root / "docs/releases").glob("*.md"):
            check_notes(notes, notes.stem, "v" + notes.stem)

    def test_assignment_notes_need_all_five_pairs(self):
        file = self.file.with_name("3.2.5.md")
        notes = (Path(__file__).resolve().parents[1] / "docs/releases" / file.name).read_text(encoding="utf-8")
        for block in notes.split("## Русский"):
            for term in ("97", "37", "Pause", "Scroll Lock"):
                self.assertIn(term, block)
        for start, end in [("Key Assignments", "Mouse Wheel Activation"),
                           ("Назначение клавиш", "Активация колесом мыши")]:
            notes = notes[:notes.index("### " + start)] + notes[notes.index("### " + end):]
        file.write_text(notes, encoding="utf-8")
        with self.assertRaises(ValueError):
            check_notes(file, "3.2.5", "v3.2.5")

    def test_search_notes_require_seven_pairs(self):
        file = self.file.with_name("3.2.6.md")
        source = Path(__file__).resolve().parents[1] / "docs/releases" / file.name
        notes = source.read_text(encoding="utf-8")
        for start, end in [("Smart Search", "Keyboard & Mouse Categories"),
                           ("Умный поиск", "Категории клавиатуры и мыши")]:
            notes = notes[:notes.index("### " + start)] + notes[notes.index("### " + end):]
        file.write_text(notes, encoding="utf-8")
        with self.assertRaises(ValueError):
            check_notes(file, "3.2.6", "v3.2.6")

    def test_low_load_notes_require_all_sections_and_both_languages(self):
        file = self.file.with_name("3.3.0.md")
        source = Path(__file__).resolve().parents[1] / "docs/releases" / file.name
        notes = source.read_text(encoding="utf-8")
        for block in notes.split("## Русский"):
            for term in ("500", "600000", "3.2.6", ".tkc"):
                self.assertIn(term, block)
        for start, end in [("Automation engine", "Interface and Help"),
                           ("Ядро автоматизации", "Интерфейс и справка")]:
            notes = notes[:notes.index("### " + start)] + notes[notes.index("### " + end):]
        file.write_text(notes, encoding="utf-8")
        with self.assertRaises(ValueError):
            check_notes(file, "3.3.0", "v3.3.0")

    def test_omit_empty_pairs(self):
        self.assertNotIn("Improvements", self.body)
        self.assertNotIn("Улучшения", self.body)
        self.validate(self.body)

    def test_untranslated(self):
        for mutation in (self.body.split("## Русский")[0], self.body.replace("Откройте справку.", "Open Help."),
                         self.body.replace("Open Help.", "Open Help.\n- Click the button.")):
            with self.assertRaises(ValueError):
                self.validate(mutation)

    def test_empty_category(self):
        with self.assertRaises(ValueError):
            self.validate(self.body.replace("- Откройте справку.", ""))

    def test_wrong_tag_or_path(self):
        with self.assertRaises(ValueError):
            self.validate(self.body, "v3.1.1")
        self.file = self.file.with_name("3.1.1.md")
        with self.assertRaises(ValueError):
            self.validate(self.body)

    def test_wrong_order(self):
        with self.assertRaises(ValueError):
            self.validate(self.body.replace("✨ New Features", "📝 Important Notes"))


class UpdateFiles(unittest.TestCase):
    def test_require_approved_digest(self):
        data = bytes(1024)
        sha = hashlib.sha256(data).hexdigest()
        with self.assertRaises(ValueError):
            update_sign.canonical("3.1.0", data + b"x", sha)
        raw = update_sign.canonical("3.1.0", data, sha.upper())
        self.assertEqual(raw, ('{"file":"HecLoop.exe","platform":"windows-x64","product":"HecLoop",'
                               '"sha256":"' + sha + '","size":1024,"version":"3.1.0"}\n').encode())


if __name__ == "__main__":
    unittest.main()
