#!/bin/sh
# Trava dos ramos órfãos de estado (20/12/2026, depois do reset dos Testes de 18/12): uma falha de rede no
# `git fetch` do estado anterior era tratada como "o ramo ainda não existe", a rodada rodava do zero e o passo
# de guardar fazia force-push por cima do estado bom (8,1 MB viraram 2,8 MB sem ninguém notar por dois dias).
#
#   sh tools/ramo.sh abrir <ramo> <pasta> [recomecar]    baixa o ramo para a pasta; falha de rede = erro (a
#                                                        rodada para sem gravar nada). Só começa do zero se o
#                                                        GitHub confirmar que o ramo não existe (ls-remote
#                                                        --exit-code devolve 2) ou se recomecar=sim.
#   sh tools/ramo.sh conferir <ramo> <pasta> [recomecar] antes do force-push: recusa gravar se o estado novo
#                                                        tiver menos da metade dos bytes do anterior, ou se o
#                                                        ramo tiver mudado desde o abrir (outra rodada gravou
#                                                        no meio). recomecar=sim dispensa as duas travas.
#   sh tools/ramo.sh registrar <ramo> <pasta>            depois de gravar (laço do intervalo): atualiza o
#                                                        registro com o commit e o tamanho que acabaram de ir.
#
# O registro fica em .ramo-antes-<ramo> na raiz do checkout (fora da pasta de dados, para não ir para o ramo).
set -eu

bytes() { du -sb "$1" 2>/dev/null | cut -f1; }

abrir() {
  ramo=$1; pasta=$2; recomecar=${3:-não}
  mkdir -p "$pasta"
  if [ "$recomecar" = "sim" ]; then
    echo "recomeçando do zero (pedido explícito)"
    echo "zero 0" > ".ramo-antes-$ramo"
    return 0
  fi
  tentativa=1
  while [ "$tentativa" -le 3 ]; do
    if git fetch -q --depth=1 origin "$ramo" 2>/dev/null; then
      git archive FETCH_HEAD | tar -x -C "$pasta"
      sha=$(git rev-parse FETCH_HEAD)
      echo "$sha $(bytes "$pasta")" > ".ramo-antes-$ramo"
      echo "ramo $ramo aberto em $pasta/ ($(bytes "$pasta") bytes, commit $sha)"
      return 0
    fi
    echo "fetch do ramo $ramo falhou (tentativa $tentativa de 3)"
    tentativa=$((tentativa + 1))
    [ "$tentativa" -le 3 ] && sleep 5
  done
  # O fetch falhou 3 vezes: só é "ramo novo" se o GitHub responder que ele não existe. Rede caída, GitHub fora
  # do ar ou qualquer outra resposta = parar a rodada aqui, sem gravar nada por cima do estado bom.
  set +e
  git ls-remote --exit-code origin "refs/heads/$ramo" >/dev/null 2>&1
  rc=$?
  set -e
  if [ "$rc" -eq 2 ]; then
    echo "ramo $ramo ainda não existe (confirmado pelo GitHub): primeira rodada"
    echo "novo 0" > ".ramo-antes-$ramo"
    return 0
  fi
  echo "::error::não deu para baixar o ramo $ramo e não dá para confirmar que ele não existe (ls-remote devolveu $rc). Parando sem gravar nada, para não zerar o estado anterior."
  exit 1
}

conferir() {
  ramo=$1; pasta=$2; recomecar=${3:-não}
  if [ "$recomecar" = "sim" ]; then
    echo "recomeço explícito: trava de tamanho dispensada"
    return 0
  fi
  [ -f ".ramo-antes-$ramo" ] || { echo "::error::sem registro do abrir do ramo $ramo; recusando gravar sem conferir."; exit 1; }
  read -r sha_antes bytes_antes < ".ramo-antes-$ramo"
  case "$sha_antes" in
    novo|zero) echo "ramo $ramo nasceu nesta rodada: nada a conferir"; return 0 ;;
  esac
  bytes_agora=$(bytes "$pasta")
  echo "ramo $ramo: antes $bytes_antes bytes, agora $bytes_agora bytes"
  if [ "$bytes_antes" -gt 0 ] && [ $((bytes_agora * 2)) -lt "$bytes_antes" ]; then
    echo "::error::o estado novo do ramo $ramo encolheu demais ($bytes_antes -> $bytes_agora bytes, menos da metade). Recusando o force-push: isto é a assinatura do reset de 18/12/2026. Se for de propósito, rode com recomecar=sim."
    exit 1
  fi
  sha_agora=$(git ls-remote origin "refs/heads/$ramo" | cut -f1)
  if [ -n "$sha_agora" ] && [ "$sha_agora" != "$sha_antes" ]; then
    echo "::error::o ramo $ramo mudou desde o início da rodada ($sha_antes -> $sha_agora). Recusando gravar por cima de uma rodada mais nova."
    exit 1
  fi
}

registrar() {
  ramo=$1; pasta=$2
  sha=$(git ls-remote origin "refs/heads/$ramo" | cut -f1)
  [ -n "$sha" ] && echo "$sha $(bytes "$pasta")" > ".ramo-antes-$ramo"
}

case "${1:-}" in
  abrir) abrir "$2" "$3" "${4:-não}" ;;
  conferir) conferir "$2" "$3" "${4:-não}" ;;
  registrar) registrar "$2" "$3" ;;
  *) echo "uso: ramo.sh abrir|conferir|registrar <ramo> <pasta> [recomecar]"; exit 2 ;;
esac
