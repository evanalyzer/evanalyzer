import evanalyzer as eva

# Against noise: a small blur first.
img = eva.gaussian_blur(kernel_size=3)
eva.show(img, "smoothed")

# Pixels brighter than Otsu's threshold become the foreground.
img = eva.threshold(thresholds=[{"method": "otsu"}])
eva.show(img, "thresholded")
