# Reator

O Reator é um gerador multibloco (FE) que usa uraninita como combustível principal.

Para construí-lo, você precisará de 36 blocos de reator em sua mão e colocá-los em uma área substituível de 3X4, então o Reator completará a construção automaticamente.

Ao gerar energia, o Reator aquece fazendo com que consuma combustível mais rápido e gerando menos FE/t, então você precisa resfriá-lo usando um refrigerante como a água, você também pode usar um refrigerante sólido como neve ou gelo para um resfriamento extra, refrigerante sólido requer refrigerante líquido para funcionar.

Mantenha o buffer do Reator cheio de combustível para uma melhor produção.

Materiais de carbono, como carvão, madeira ..., irão melhorar a eficiência do combustível e adicionar +180 C de calor.

Redstone irá acelerar a produção e o consumo de combustível e irá adicionar +120 C de calor.

O Reator irá parar quando estiver cheio e iniciar quando tiver menos de 70% de energia se o modo automático estiver ativado.

<GameScene zoom="3" interactive={true}>
  <ImportStructure src="scenes/reactor.snbt" />
</GameScene>

<RecipeFor id="powah:reactor_starter" />
<RecipeFor id="powah:reactor_basic" />
<RecipeFor id="powah:reactor_hardened" />
