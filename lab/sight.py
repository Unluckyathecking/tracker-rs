"""Finds things on a picture of the screen by their colours, as an eye does."""

HEADERS = [(0x0B, 0x3C, 0x44), (0x0A, 0x23, 0x27)]
BUTTONS = [(0x00, 0x70, 0x7A), (0x3C, 0xC0, 0xC8)]


class Sight:
    """A picture as bytes: red, green and blue for each pixel."""

    def __init__(self, width, height, data):
        self.width, self.height, self.data = width, height, data

    def at(self, x, y):
        k = 3 * (y * self.width + x)
        return self.data[k : k + 3]

    def runs(self, line, is_it, gap=0):
        """The longest run in a list of colours, as its first and last place."""
        best, first, last = None, None, None
        for k, colour in enumerate(line):
            if is_it(colour):
                if first is None or k - last > gap + 1:
                    first = k
                last = k
                if best is None or last - first > best[1] - best[0]:
                    best = first, last
        return best

    def row(self, y):
        line = self.data[3 * y * self.width : 3 * (y + 1) * self.width]
        return list(zip(line[::3], line[1::3], line[2::3]))

    def column(self, x):
        return [self.at(x, y) for y in range(self.height)]

    def header(self):
        """Left, right and top of the dark bar across the top of the window."""
        for y in range(self.height):
            run = self.runs(self.row(y), near(HEADERS))
            if run and run[1] - run[0] > 600:
                return run[0], run[1] + 1, y
        return None

    def main_button(self):
        """Left, right and middle height of the coloured button on the first screen."""
        for y in range(self.height // 4, self.height):
            run = self.runs(self.row(y), near(BUTTONS), 0)
            if run and run[1] - run[0] > 90:
                return run[0], run[1], y + 15
        return None

    def dialog_button(self):
        """The coloured button of a dialog, which darkens the first screen behind it."""
        if self.main_button():
            return None
        for y in range(self.height // 5, self.height):
            run = self.runs(self.row(y), near(BUTTONS))
            if run and 38 < run[1] - run[0] < 85:
                # The mouse may hide a part of the button, so it is looked at up and down.
                line = self.column(run[0] + 3)[y - 40 : y + 40]
                high, low = self.runs(line, near(BUTTONS))
                if low - high > 15:
                    return run[0], run[1], y - 40 + (high + low) // 2
        return None

    def rule(self):
        """Both ends of the sample's metre rule: x, bottom and top."""
        left, right, top = self.header()
        found = None
        for x in range(left, (left + right) // 2):
            run = self.runs(self.column(x), is_wood, 25)
            if run and run[0] > top and (found is None or run[1] - run[0] > found[2] - found[1]):
                found = x, run[0], run[1]
        if found is None or found[2] - found[1] < 150:
            return None
        x, high, low = found
        rows = [self.runs(self.row(y), is_wood) for y in range(high + 5, low - 5, 3)]
        across = min(row[0] for row in rows if row), max(row[1] for row in rows if row)
        # The wood is 252 pixels of the clip high, with 4 of ink at each end.
        ink = 4 * (low - high + 1) / 252
        return (across[0] + across[1]) / 2, low + 1 + ink, high - ink

    def ball(self):
        """The middle of the red ball beside the rule."""
        x, low, high = self.rule()
        seen = [
            (px, py)
            for py in range(round(high), round(low))
            for px in range(round(x), self.header()[1])
            if is_red(self.at(px, py))
        ]
        if len(seen) < 200:
            return None
        return tuple(sum(part) / len(seen) for part in zip(*seen))


def near(colours, by=9):
    return lambda c: any(all(abs(a - b) <= by for a, b in zip(c, colour)) for colour in colours)


def is_wood(c):
    return c[0] > 225 and 190 < c[1] < 235 and 80 < c[2] < 150


def is_red(c):
    return c[0] > 180 and c[1] < 100 and c[2] < 80
