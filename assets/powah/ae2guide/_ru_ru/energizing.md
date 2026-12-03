# Электризация

Зарядная сфера создаёт новые элементы путём электризации компонентов. Для своей работы требует хотя бы один зарядоотвод в области 4 блоков. Скорость процесса зависит от количества зарядоотводов и их мощности.

Саму сферу не нужно подключать к источнику FE-энергии, в отличие от зарядоотводов, требующих её для своей работы.

Сфера и зарядоотвод автоматически привязываются друг к другу. <ItemLink id="powah:wrench" /> в режиме привязки поможет вам перенастроить их.

<GameScene zoom="3" interactive={true}>
  <ImportStructure src="scenes/energizing.snbt" />
</GameScene>

<RecipeFor id="powah:energizing_orb" />
<RecipeFor id="powah:energizing_rod_starter" />
<RecipeFor id="powah:energizing_rod_basic" />
