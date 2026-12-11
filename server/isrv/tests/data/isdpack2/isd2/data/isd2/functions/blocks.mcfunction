# 블록 태그 인수: execute if block #tag, fill replace #tag
setblock ~2 ~ ~ minecraft:oak_log
execute if block ~2 ~ ~ #minecraft:logs run tellraw @a {"text":"isd2 log ok"}
execute if block ~2 ~ ~ #minecraft:logs[axis=x] run tellraw @a {"text":"isd2 axis wrong"}
fill ~1 ~ ~-1 ~3 ~ ~1 minecraft:glass replace #minecraft:logs
execute if block ~2 ~ ~ minecraft:glass run tellraw @a {"text":"isd2 fill ok"}
setblock ~2 ~ ~ minecraft:air
