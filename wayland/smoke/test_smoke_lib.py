"""Self-tests for the analysis code (no phone needed): python3 -m unittest discover wayland/smoke"""
import unittest

from PIL import Image, ImageDraw

import logs
import shots


def canvas(w=1280, h=2772):
    return Image.new("RGB", (w, h), (0, 0, 0))


class ShotsTest(unittest.TestCase):
    def window(self, offset=(0, 0)):
        img = canvas()
        d = ImageDraw.Draw(img)
        x0, y0 = 240 + offset[0], 1086 + offset[1]
        d.rectangle([x0, y0, x0 + 799, y0 + 599], fill=(124, 124, 124))
        d.ellipse([x0 + 250, y0 + 150, x0 + 550, y0 + 450], fill=(30, 200, 90))
        return img

    def test_window_found_and_centered(self):
        img = self.window()
        bb = shots.window_bbox(img)
        self.assertEqual(bb, (240, 1086, 1040, 1686))
        self.assertTrue(shots.is_centered(bb, img.size))
        self.assertFalse(shots.is_centered(shots.window_bbox(self.window((60, 0))), img.size))

    def test_blank_screen_has_no_window(self):
        self.assertIsNone(shots.window_bbox(canvas()))

    def test_stray_pixels_are_counted_outside_the_animated_circle_only(self):
        img = self.window()
        bb = shots.window_bbox(img)
        bg = (124, 124, 124)
        self.assertEqual(shots.stray_pixels(img, bb, bg), 0)
        ImageDraw.Draw(img).line([bb[0] + 5, bb[1] + 5, bb[0] + 200, bb[1] + 5], fill=(255, 0, 255), width=3)  # a streak in the corner
        self.assertGreater(shots.stray_pixels(img, bb, bg), 10)

    def test_text_bbox(self):
        img = Image.new("RGB", (400, 200), (36, 36, 36))
        self.assertIsNone(shots.text_bbox(img, (0, 0, 400, 100), (36, 36, 36)))
        ImageDraw.Draw(img).rectangle([10, 10, 60, 28], fill=(230, 230, 230))
        self.assertEqual(shots.text_bbox(img, (0, 0, 400, 100), (36, 36, 36)), (10, 10, 61, 29))

    def test_bars(self):
        img = canvas()
        d = ImageDraw.Draw(img)
        for i, c in enumerate(shots.BARS_AS_CAPTURED):
            d.rectangle([0, i * 462, 1279, (i + 1) * 462 - 1], fill=c)
        self.assertEqual(shots.bars_match(img), [])
        d.rectangle([0, 0, 1279, 461], fill=(0, 255, 0))
        self.assertEqual(len(shots.bars_match(img)), 1)

    def test_landscape_upright_vs_rotated(self):
        up = Image.new("RGB", (2772, 1280), (36, 36, 36))
        ImageDraw.Draw(up).rectangle([4, 4, 300, 24], fill=(230, 230, 230))
        self.assertTrue(shots.landscape_upright(up)[0])
        rot = Image.new("RGB", (2772, 1280), (36, 36, 36))
        ImageDraw.Draw(rot).rectangle([4, 900, 30, 1270], fill=(230, 230, 230))  # text running up the left edge
        ok, why = shots.landscape_upright(rot)
        self.assertFalse(ok, why)
        self.assertFalse(shots.landscape_upright(Image.new("RGB", (1280, 2772)))[0])


LOG = """\
11-29 18:00:00.100  100  100 I twl     : twl_core::compositor: stats/s: commits 5043 frames 121 busy 4521 skipped 0 ticks 4642 imports 121 (avg 378 us) cb_done 0 released 5043 | waiting: frame_cbs 0
11-29 18:00:00.200 1353 1353 E mali_gralloc: Usage not permitted! format = R8
11-29 18:00:01.000  200  200 E twl     : twl_core::render: swapchain: boom
11-29 18:00:02.000  300  300 F DEBUG   : *** *** *** *** *** *** *** *** *** *** *** *** *** *** *** ***
11-29 18:00:03.000  400  400 E AndroidRuntime: FATAL EXCEPTION: main
11-29 18:00:04.000  500  500 E MESA    : panvk: something broke
"""


class LogsTest(unittest.TestCase):
    def test_findings(self):
        f = logs.check(LOG)
        texts = [x.text for x in f]
        self.assertTrue(any("compositor: " in t and "boom" in t for t in texts))
        self.assertTrue(any(t.startswith("native crash") for t in texts))
        self.assertTrue(any(t.startswith("java crash") for t in texts))
        self.assertTrue(any(t.startswith("driver") for t in texts))
        self.assertFalse(any("gralloc" in t for t in texts), "known system noise is allowed")
        self.assertTrue(all(x.level == "fail" for x in f))

    def test_clean_log_has_no_findings(self):
        self.assertEqual(logs.check("11-29 18:00:00.100  100  100 I twl     : twl_core::android: serving /x\n"), [])

    def test_stats(self):
        rows = logs.parse_stats(LOG)
        self.assertEqual(rows[0]["frames"], 121)
        self.assertEqual(rows[0]["imports"], 121)
        self.assertEqual(rows[0]["import_us"], 378)


if __name__ == "__main__":
    unittest.main()
