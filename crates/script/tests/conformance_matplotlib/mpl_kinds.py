import matplotlib.pyplot as plt
import figdump

fig, axs = plt.subplots(2, 2, figsize=(8, 6))
axs[0, 0].bar(["ctrl", "drug A", "drug B"], [12, 18.5, 9], yerr=[1.5, 2, 1], capsize=4)
axs[0, 0].set_title("Cell count")
axs[0, 1].hist([1.2, 2.3, 2.1, 3.3, 3.1, 3.7, 4.2, 2.8, 2.9, 3.0, 3.4, 1.9], bins=6, label="area")
axs[0, 1].legend()
axs[1, 0].boxplot([[1, 2, 3, 4, 10], [2, 3, 4, 5], [3, 3.5, 4, 6]], tick_labels=["A", "B", "C"])
axs[1, 1].errorbar([1, 2, 3, 4], [10, 100, 1000, 3000], yerr=[2, 20, 100, 300], fmt="o-", label="growth")
axs[1, 1].set_yscale("log")
axs[1, 1].fill_between([1, 2, 3, 4], [5, 50, 500, 2000], [20, 200, 2000, 5000], alpha=0.2)
axs[1, 1].legend()
fig.suptitle("Overview")
figdump.dump(fig)

fig, axs = plt.subplots(1, 3, sharey=True)
for i, a in enumerate(axs):
    a.plot([0, 1, 2], [i, i + 1, i * 2], marker="o")
figdump.dump(fig)

fig, ax = plt.subplots()
ax.barh([1, 2, 3], [0.5, 1.5, 1.0], color="tab:green")
ax.set_xlim(0, 2)
ax.invert_yaxis()
figdump.dump(fig)
