# 反应堆

反应堆是一种以晶质铀为燃料的多方块 FE 产能器。

要想建造一个反应堆，你需要将 36 个反应堆方块放入快捷栏中，并准备一块 3*4*3 格大小的可建造区域。在该区域的中心放置一个反应堆方块后，它会自动完成建造。

反应堆会在产能时升温，此时它会更快地消耗燃料，每刻产出的 FE 也会减少，所以你需要水作为流体冷却剂为之降温，同时你也可以使用冰、干冰等固体冷却剂进行额外的冷却；固体冷却剂生效需要流体冷却剂作为前置条件。

保证反应堆的缓存充满燃料以使其更好地产出能量。

包括木头、煤炭在内的含碳材料可以提升燃料效益，同时使反应堆升温 180 C。

红石可以提升能量产出与燃料消耗速度，同时使反应堆升温 120 C。

自动模式下，反应堆会在能量缓存满的时候停止并在能量少于 70% 时启动。

<GameScene zoom="3" interactive={true}>
  <ImportStructure src="scenes/reactor.snbt" />
</GameScene>

<RecipeFor id="powah:reactor_starter" />
<RecipeFor id="powah:reactor_basic" />
<RecipeFor id="powah:reactor_hardened" />
