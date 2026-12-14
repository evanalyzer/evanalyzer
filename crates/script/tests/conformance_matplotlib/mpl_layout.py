import matplotlib.pyplot as plt
import figdump

# tight_layout with titles, labels and a suptitle
fig, axs = plt.subplots(2, 2, figsize=(8, 6))
axs[0, 0].bar(["ctrl", "drug A", "drug B"], [12, 18.5, 9], yerr=[1.5, 2, 1], capsize=4)
axs[0, 0].set_title("Cell count")
axs[0, 0].set_ylabel("cells / image")
axs[0, 1].hist([1.2, 2.3, 2.1, 3.3, 3.1, 3.7, 4.2, 2.8, 2.9, 3.0, 3.4, 1.9], bins=6, histtype="step")
axs[1, 0].plot([-3, -1, 0, 2], [-0.5, 0.25, -0.125, 1.5])
axs[1, 0].set_title("Boxes")
axs[1, 1].plot([1, 10, 100, 1000], [3, 1, 4, 1])
axs[1, 1].set_xscale("log")
axs[1, 1].set_xlabel("dose")
fig.suptitle("Overview")
fig.tight_layout()
figdump.dump(fig)

# error bars after bars: caps, colours and the cycle
fig, ax = plt.subplots()
ax.bar([1, 2], [3, 4], yerr=[0.5, 0.25])
ax.errorbar([1, 2, 3], [2, 3, 2.5], yerr=0.3, fmt="s--", capsize=2, label="e")
ax.plot([1, 3], [1, 1], label="after")
ax.axvline(2, color="gray", ls=":")
ax.legend(loc="best")
figdump.dump(fig)

# scatter with sizes, rotated tick labels and a horizontal legend place
fig, ax = plt.subplots(figsize=(5, 4))
ax.scatter([1, 2, 3, 4], [10, -20, 30, -5], s=[10, 40, 90, 160], label="pts")
ax.scatter([1.5, 2.5], [0, 5], marker="^", color="tab:red", label="tri")
ax.set_xticks([1, 2, 3, 4], ["one", "two", "three", "four"], rotation=45)
ax.set_ylim(-30, 40)
ax.grid(True)
ax.legend(loc="upper left")
fig.tight_layout()
figdump.dump(fig)

# small numbers, offset and stepfilled histogram
fig, ax = plt.subplots()
ax.hist([0.0001, 0.0002, 0.00025, 0.0003, 0.00031, 0.0004], bins=4, histtype="stepfilled", alpha=0.5)
ax.plot([0.0001, 0.0004], [100000.5, 100002.5])
figdump.dump(fig)

# The x label is beside the offset text (1e6), not below it.
fig, ax = plt.subplots()
ax.plot([0, 2500000], [0, 3000000])
ax.set_xlabel("area")
ax.set_ylabel("count")
fig.tight_layout()
figdump.dump(fig)
