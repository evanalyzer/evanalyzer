import evanalyzer as eva

least = eva.param(0.01, name="Least foreground (share)")

img = eva.gaussian_blur(kernel_size=3)
mask = eva.threshold(img, thresholds=[{"method": "Otsu"}])

# Too little foreground: Otsu was too strict here - take a gentler method.
if mask.max() == 0 or mask.mean() < least * mask.max():
    print("little foreground with Otsu, trying Triangle")
    mask = eva.threshold(img, thresholds=[{"method": "Triangle"}])

eva.connected_components(mask, min_size=5)
