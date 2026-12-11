/***************************************************************************
    Copyright (C) 2026 Tellico-Plus contributors
 ***************************************************************************/

/***************************************************************************
 *                                                                         *
 *   This program is free software; you can redistribute it and/or         *
 *   modify it under the terms of the GNU General Public License as        *
 *   published by the Free Software Foundation; either version 2 of        *
 *   the License, or (at your option) any later version accepted           *
 *   by the membership of KDE e.V. (or its successor approved by           *
 *   the membership of KDE e.V.), which shall act as a proxy               *
 *   defined in Section 14 of version 3 of the license.                    *
 *                                                                         *
 *   This program is distributed in the hope that it will be useful,       *
 *   but WITHOUT ANY WARRANTY; without even the implied warranty of        *
 *   MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the         *
 *   GNU General Public License for more details.                          *
 *                                                                         *
 *   You should have received a copy of the GNU General Public License    *
 *   along with this program.  If not, see <http://www.gnu.org/licenses/>. *
 *                                                                         *
 ***************************************************************************/

#include "linkfieldwidget.h"
#include "../field.h"
#include "../fieldformat.h"
#include "../collection.h"
#include "../entry.h"
#include "../document.h"
#include "../controller.h"
#include "../tellico_debug.h"

#include <KLocalizedString>

#include <QVBoxLayout>
#include <QHBoxLayout>
#include <QListWidget>
#include <QPushButton>
#include <QInputDialog>
#include <QIcon>

using Tellico::GUI::LinkFieldWidget;

LinkFieldWidget::LinkFieldWidget(Tellico::Data::FieldPtr field_, QWidget* parent_)
    : FieldWidget(field_, parent_) {

  QWidget* box = new QWidget(this);
  QVBoxLayout* boxLayout = new QVBoxLayout(box);
  boxLayout->setContentsMargins(0, 0, 0, 0);

  m_list = new QListWidget(box);
  m_list->setSelectionMode(QAbstractItemView::SingleSelection);
  m_list->setDragEnabled(false);
  // clicking a link opens the linked entry
  connect(m_list, &QListWidget::itemDoubleClicked, this, &LinkFieldWidget::slotOpenLink);
  connect(m_list, &QListWidget::itemActivated, this, &LinkFieldWidget::slotOpenLink);
  boxLayout->addWidget(m_list, 1);

  QHBoxLayout* btnLayout = new QHBoxLayout();
  btnLayout->setContentsMargins(0, 0, 0, 0);
  btnLayout->addStretch(1);

  m_addButton = new QPushButton(QIcon::fromTheme(QStringLiteral("list-add")), i18n("Add Link..."), box);
  m_removeButton = new QPushButton(QIcon::fromTheme(QStringLiteral("list-remove")), i18n("Remove Link"), box);
  m_upButton = new QPushButton(QIcon::fromTheme(QStringLiteral("arrow-up")), i18n("Move Up"), box);
  m_downButton = new QPushButton(QIcon::fromTheme(QStringLiteral("arrow-down")), i18n("Move Down"), box);

  btnLayout->addWidget(m_addButton);
  btnLayout->addWidget(m_removeButton);
  btnLayout->addWidget(m_upButton);
  btnLayout->addWidget(m_downButton);
  boxLayout->addLayout(btnLayout, 0);

  connect(m_addButton, &QPushButton::clicked, this, &LinkFieldWidget::slotAddLink);
  connect(m_removeButton, &QPushButton::clicked, this, &LinkFieldWidget::slotRemoveLink);
  connect(m_upButton, &QPushButton::clicked, this, &LinkFieldWidget::slotMoveUp);
  connect(m_downButton, &QPushButton::clicked, this, &LinkFieldWidget::slotMoveDown);
  connect(m_list, &QListWidget::itemSelectionChanged, this, &LinkFieldWidget::slotUpdateButtons);
  connect(m_list->model(), &QAbstractItemModel::rowsInserted, this, &LinkFieldWidget::checkModified);
  connect(m_list->model(), &QAbstractItemModel::rowsRemoved, this, &LinkFieldWidget::checkModified);

  slotUpdateButtons();
  m_widget = box;
  registerWidget();
}

QString LinkFieldWidget::text() const {
  // return the entry ids in the current list order, separated by the multiple-value delimiter
  QStringList ids;
  for(int i = 0; i < m_list->count(); ++i) {
    const QString id = m_list->item(i)->data(Qt::UserRole).toString();
    if(!id.isEmpty()) {
      ids << id;
    }
  }
  return ids.join(FieldFormat::delimiterString());
}

void LinkFieldWidget::setTextImpl(const QString& text_) {
  QStringList ids;
  if(!text_.isEmpty()) {
    ids = FieldFormat::splitValue(text_);
  }
  populateList(ids);
}

void LinkFieldWidget::clearImpl() {
  m_list->clear();
  editMultiple(false);
  slotUpdateButtons();
}

QWidget* LinkFieldWidget::widget() {
  return m_widget;
}

void LinkFieldWidget::slotAddLink() {
  Tellico::Data::CollPtr coll = Tellico::Data::Document::self()->collection();
  if(!coll || coll->entryCount() == 0) {
    return;
  }

  // build a list of all entries in the collection, excluding the current one
  QStringList titles;
  QList<int> ids;
  for(const auto& entry : coll->entries()) {
    if(m_currentEntry && entry == m_currentEntry) {
      continue; // no self-links
    }
    titles << QStringLiteral("%1 [%2]").arg(entry->title()).arg(entry->id());
    ids << entry->id();
  }
  if(titles.isEmpty()) {
    return;
  }

  bool ok;
  const QString choice = QInputDialog::getItem(this, i18n("Add Link"),
                                               i18n("Select an entry to link to:"),
                                               titles, 0, false, &ok);
  if(!ok || choice.isEmpty()) {
    return;
  }
  const int idx = titles.indexOf(choice);
  if(idx < 0 || idx >= ids.count()) {
    return;
  }

  // links may be added in any order; append at the end of the list
  const QString idStr = QString::number(ids.at(idx));
  for(int i = 0; i < m_list->count(); ++i) {
    if(m_list->item(i)->data(Qt::UserRole).toString() == idStr) {
      return; // already linked
    }
  }
  Tellico::Data::EntryPtr target = coll->entryById(ids.at(idx));
  if(!target) {
    return; // entry vanished, should not happen
  }
  auto item = new QListWidgetItem(target->title(), m_list);
  item->setData(Qt::UserRole, idStr);
  m_list->setCurrentItem(item);
  checkModified();
}

void LinkFieldWidget::slotRemoveLink() {
  const int row = m_list->currentRow();
  if(row < 0 || row >= m_list->count()) {
    return;
  }
  delete m_list->takeItem(row);
  checkModified();
}

void LinkFieldWidget::slotMoveUp() {
  const int row = m_list->currentRow();
  if(row < 1) {
    return;
  }
  QListWidgetItem* item = m_list->takeItem(row);
  m_list->insertItem(row-1, item);
  m_list->setCurrentItem(item);
  checkModified();
}

void LinkFieldWidget::slotMoveDown() {
  const int row = m_list->currentRow();
  if(row < 0 || row > m_list->count()-2) {
    return;
  }
  QListWidgetItem* item = m_list->takeItem(row);
  m_list->insertItem(row+1, item);
  m_list->setCurrentItem(item);
  checkModified();
}

void LinkFieldWidget::slotOpenLink(QListWidgetItem* item_) {
  if(!item_) {
    return;
  }
  bool ok;
  const int id = item_->data(Qt::UserRole).toInt(&ok);
  if(!ok || id < 0) {
    return;
  }
  Tellico::Data::CollPtr coll = Tellico::Data::Document::self()->collection();
  if(!coll) {
    return;
  }
  Tellico::Data::EntryPtr entry = coll->entryById(id);
  if(entry) {
    // open the linked entry in the entry editor
    Tellico::Controller::self()->editEntry(entry);
  }
}

void LinkFieldWidget::slotUpdateButtons() {
  const int row = m_list->currentRow();
  m_removeButton->setEnabled(row > -1);
  m_upButton->setEnabled(row > 0);
  m_downButton->setEnabled(row > -1 && row < m_list->count()-1);
}

void LinkFieldWidget::populateList(const QStringList& ids_) {
  m_list->blockSignals(true);
  m_list->clear();
  Tellico::Data::CollPtr coll = Tellico::Data::Document::self()->collection();
  foreach(const QString& idStr, ids_) {
    bool ok;
    const int id = idStr.toInt(&ok);
    if(!ok) {
      continue;
    }
    Tellico::Data::EntryPtr entry = coll ? coll->entryById(id) : Tellico::Data::EntryPtr();
    auto item = new QListWidgetItem(entry ? entry->title() : i18n("Unknown Entry"), m_list);
    item->setData(Qt::UserRole, idStr);
  }
  m_list->blockSignals(false);
}
