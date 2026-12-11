import matplotlib.pyplot as plt
import figdump

fig, ax = plt.subplots()
ax.plot([1, 2, 3, 4], [1, 4, 9, 16], "o-", label="squares")
ax.plot([1, 2, 3, 4], [2, 3, 5, 4], "--", color="tab:red", lw=2, label="other")
ax.bar([1, 2, 3], [3, 5, 2], label="bars")
ax.axhline(8, color="k", lw=0.8)
ax.text(1.5, 12, "note")
ax.set_title("A title")
ax.set_xlabel("x")
ax.set_ylabel("value")
ax.legend()
figdump.dump(fig)

fig, ax = plt.subplots(figsize=(4, 3))
ax.scatter([0.001, 0.002, 0.003], [1e-6, 5e-6, 2e-6])
ax.plot([0.001, 0.003], [-2e-6, 7e-6])
figdump.dump(fig)

fig, ax = plt.subplots()
ax.plot([0, 1, 2], [1000000, 3000000, 2000000], "s:")
ax.set_xticks([0, 1, 2], ["zero", "one", "two"])
figdump.dump(fig)
