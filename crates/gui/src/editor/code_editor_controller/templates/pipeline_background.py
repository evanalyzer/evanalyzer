import evanalyzer as eva

size = eva.param(49, name="Background blur")

# The background: the image blurred until the objects are gone.
img = eva.image()
background = eva.gaussian_blur(img, kernel_size=size, sigma=8)
eva.show(background, "background")

# The image without it; the next command works on that.
img = img - background
eva.show(img, "without background")

eva.threshold(thresholds=[{"method": "otsu"}])
eva.connected_components(min_size=5)
