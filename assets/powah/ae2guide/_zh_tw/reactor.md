# 反應堆

反應堆是多方塊的發電設備，使用晶質鈾礦作為主要燃料。

要建造它，您需要將36個反應堆方塊放在手中，並將它們放置在3X4區域中，然後反應堆將自動完成搭建。

產生能量時，反應堆溫度上升，會使其更快的消耗燃料，這會產生更少的FE/t，所以你需要冷卻它（比如水），你也可以使用固體冷卻劑，如雪球或冰塊，來獲得額外降溫，固體冷卻劑需要冷卻液才能工作。

保持反應堆緩存區內充滿材料，以便更好地產能。

碳材料，比如煤、木頭...，可提高燃料效率並增加+180℃的熱量。

紅石將加快生產和燃料消耗，並將增加+120℃的熱量。

如果自動模式開啟，反應堆將在滿能量時停止運行，並在能量不足70％時啟動。

<GameScene zoom="3" interactive={true}>
  <ImportStructure src="scenes/reactor.snbt" />
</GameScene>

<RecipeFor id="powah:reactor_starter" />
<RecipeFor id="powah:reactor_basic" />
<RecipeFor id="powah:reactor_hardened" />
