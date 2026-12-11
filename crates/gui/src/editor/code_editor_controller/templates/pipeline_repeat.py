import evanalyzer as eva

# A setting of the step: change it without touching the code.
rounds = eva.param(3, name="Rounds")

img = eva.image()
for i in range(rounds):
    img = eva.gaussian_blur(img, kernel_size=3)
print(f"blurred {rounds} times")
