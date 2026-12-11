# isdpack 시험: 불러올 때 한 번
scoreboard objectives add isd dummy
scoreboard players add loads isd 1
tellraw @a {"text":"isd loaded"}
