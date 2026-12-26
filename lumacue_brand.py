from PIL import Image, ImageDraw


def app_icon():
    image = Image.new("RGBA", (256, 256))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((4, 4, 252, 252), radius=62, fill="#18171c", outline="#433840", width=5)
    for x, top, bottom, shade in [(49, 104, 151, "#ffcbab"), (88, 59, 195, "#ffb998"),
                                  (127, 89, 166, "#ff9378"), (166, 115, 166, "#ff715d")]:
        draw.rounded_rectangle((x, top, x+23, bottom), radius=11, fill=shade)
    draw.rounded_rectangle((88, 174, 192, 197), radius=11, fill="#ffb998")
    draw.ellipse((164, 54, 204, 94), fill="#ff443d")
    return image
